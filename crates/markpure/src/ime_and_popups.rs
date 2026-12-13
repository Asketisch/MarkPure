//! WYSIWYG 浮动格式化/图片/表格气泡、光标锚定 `/` `@` `[[` 自动补全弹层、编辑器右键菜单及原生输入法 (`EntityInputHandler`)。
//!
//! 这些浮层画在编辑画布上方、与画布同处一棵元素树，每个都挂了
//! `on_any_mouse_down(.., cx.stop_propagation())`：鼠标按下不再冒泡到画布的处理器
//! （它会把选区换成光标、挪走光标、清掉工具栏状态）。回归：选中文字后点浮动格式条
//! 的「加粗」只会清掉选区；右键菜单的「复制」复制不到东西。做法与 gpui-component
//! 的对话框 / 菜单项一致。

pub use crate::context_menus::render_global_context_menu;

use crate::commands_exec::{
    execute_app_command, open_modal_with_focus, save_active_tab, wysiwyg_copy, wysiwyg_cut,
    wysiwyg_paste, wysiwyg_select_all,
};
use crate::context_menus::ctx_item;
use crate::i18n_helpers::quick_insert_text;
use crate::popup_state::popup_still_valid;
use crate::state::{EditorPopup, MarkPureWindow, ModalKind, now_ms};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::toolbar::edit_selection;
use crate::ui_chrome::{icon_btn, observed};
use crate::wysiwyg_canvas::{pf, screen_pt_to_doc};
use gpui_kit::{
    Bounds, Context, EntityInputHandler, InteractiveElement as _, ParentElement as _, Pixels,
    Point, SharedString, StatefulInteractiveElement as _, Styled, UTF16Selection, Window,
    component::{button::{Button, ButtonVariants as _}, h_flex, v_flex},
    div, px,
};
use gpui_kit::TestSupportExt as _;

use markdown::ast::ImageAlign;
use mp_editor::{
    AppCommand, TableTool, ViewMode, apply_quick_insert, apply_table_tool, complete_wikilink, search_quick_insert,
    table_cell_at, toggle_inline_wrap, update_image_attrs, wikilink_candidates,
};
use mt_core::selection::Selection;
use std::ops::Range;

pub fn attach_floating_overlays(
    mut root: gpui_kit::Div,
    win: &MarkPureWindow,
    cx: &mut Context<MarkPureWindow>,
) -> gpui_kit::Div {
    let t = &win.cached_resolved_theme;
    // 浮动工具栏贴在编辑区右上角；查找栏开着时它多占一行，工具栏整体下移。
    let overlay_top = if win.find_open { 100.0 } else { 52.0 };

    // 1. 选区浮动格式条（全 SVG 图标）。查找栏开着时不显示：它和查找栏画在同一
    //    高度，会盖住「上一个 / 下一个 / 全部替换」——查找时选中的是匹配，不是要
    //    格式化的文字。回归：查找栏里点「下一个」实际点到的是「斜体」。
    if !win.find_open
        && let Some(tab) = win.manager.active_tab()
        && tab.selection.primary().is_some_and(|r| !r.is_empty())
    {
        root = root.child(
            h_flex()
                .id("sel-toolbar").test_support()
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .absolute()
                .top(px(12.0))
                .right(px(20.0))
                .gap_0p5()
                .px_1p5()
                .py_1()
                .rounded_lg()
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .bg(rgba_to_hsla(t.bg_secondary))
                .child(icon_btn("sb-b", "bold", win.tr("toolbar.bold", "Bold"), false, t, cx.listener(|this, _, win, cx| edit_selection(this, win, cx, |tb| toggle_inline_wrap(tb, "**", now_ms())))))
                .child(icon_btn("sb-i", "italic", win.tr("toolbar.italic", "Italic"), false, t, cx.listener(|this, _, win, cx| edit_selection(this, win, cx, |tb| toggle_inline_wrap(tb, "*", now_ms())))))
                .child(icon_btn("sb-c", "code", win.tr("toolbar.inline_code", "Code"), false, t, cx.listener(|this, _, win, cx| edit_selection(this, win, cx, |tb| toggle_inline_wrap(tb, "`", now_ms())))))
                .child(icon_btn("sb-s", "strikethrough", win.tr("toolbar.strikethrough", "Strike"), false, t, cx.listener(|this, _, win, cx| edit_selection(this, win, cx, |tb| toggle_inline_wrap(tb, "~~", now_ms())))))
                .child(icon_btn("sb-h", "highlighter", win.tr("toolbar.highlight", "Highlight"), false, t, cx.listener(|this, _, win, cx| edit_selection(this, win, cx, |tb| toggle_inline_wrap(tb, "==", now_ms())))))
                .child(icon_btn("sb-l", "link", win.tr("dialog.insert_link", "Insert Link"), false, t, cx.listener(|this, _, w, cx| open_modal_with_focus(this, ModalKind::LinkPrompt, w, cx)))),
        );
    }

    // 2. 图片浮动对齐与尺寸调整栏
    if let Some(range) = win.active_image_hit.clone() {
        let (r1, r2, r3, r4, r5) = (range.clone(), range.clone(), range.clone(), range.clone(), range);
        root = root.child(
            h_flex()
                .id("img-toolbar").test_support()
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .absolute()
                .bottom(px(16.0))
                .right(px(20.0))
                .gap_1()
                .px_2()
                .py_1()
                .rounded_lg()
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .bg(rgba_to_hsla(t.bg_secondary))
                .child(Button::new("im-300").secondary().compact().label("300px").on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { update_image_attrs(tb, r1.clone(), Some(300.0), ImageAlign::Center, false, now_ms()); } cx.notify(); })))
                .child(Button::new("im-left").secondary().compact().label(win.tr("image.align_left", "Left").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { update_image_attrs(tb, r2.clone(), None, ImageAlign::Left, false, now_ms()); } cx.notify(); })))
                .child(Button::new("im-ctr").secondary().compact().label(win.tr("image.align_center", "Center").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { update_image_attrs(tb, r3.clone(), None, ImageAlign::Center, false, now_ms()); } cx.notify(); })))
                .child(Button::new("im-rgt").secondary().compact().label(win.tr("image.align_right", "Right").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { update_image_attrs(tb, r4.clone(), None, ImageAlign::Right, false, now_ms()); } cx.notify(); })))
                .child(Button::new("im-del").danger().compact().label(win.tr("image.delete", "Delete").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { update_image_attrs(tb, r5.clone(), None, ImageAlign::Inline, true, now_ms()); } this.active_image_hit = None; cx.notify(); }))),
        );
    }

    // 3. 表格浮动增删行列栏：挂在光标所在的单元格上——光标挪到哪一格就对哪一格
    //    操作，离开表格就消失。回归：此前目标格是点单元格那一刻记下的，用 Tab
    //    把光标挪走之后工具栏仍作用在原来那一格。预览是阅读视图，不给编辑工具。
    if win.view_mode() != ViewMode::Preview
        && let Some(tab) = win.manager.active_tab()
        && table_cell_at(tab, tab.selection.primary_position().unwrap_or(0)).is_some()
    {
        let bar = |id: &'static str, label: String, danger: bool, tool: TableTool, cx: &mut Context<MarkPureWindow>| {
            let mut btn = Button::new(id).compact().label(label);
            if danger {
                btn = btn.danger();
            } else {
                btn = btn.secondary();
            }
            btn.on_click(cx.listener(move |this, _, _, cx| this.table_tool(tool, cx)))
        };
        let label = |key: &str, fallback: &str| win.tr(key, fallback).to_string();
        root = root.child(
            h_flex()
                .id("tbl-toolbar").test_support()
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .absolute()
                .top(px(overlay_top))
                .right(px(20.0))
                .gap_1()
                .px_2()
                .py_1()
                .rounded_lg()
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .bg(rgba_to_hsla(t.bg_secondary))
                .child(observed("tb-ar-hit", bar("tb-ar", label("table.add_row", "+Row"), false, TableTool::AddRow, cx)))
                .child(observed("tb-ac-hit", bar("tb-ac", label("table.add_col", "+Col"), false, TableTool::AddColumn, cx)))
                .child(observed("tb-dr-hit", bar("tb-dr", label("table.del_row", "-Row"), true, TableTool::DeleteRow, cx)))
                .child(observed("tb-dc-hit", bar("tb-dc", label("table.del_col", "-Col"), true, TableTool::DeleteColumn, cx))),
        );
    }

    // 4. 光标锚定的 `/` `@` `[[` 补全与编辑器右键菜单
    // 光标已经离开触发文字的补全弹层不再画（下一帧按键时会被收起）。
    if let Some(pop) = &win.popup_menu
        && win.manager.active_tab().is_none_or(|tab| popup_still_valid(tab, pop))
    {
        let (ax, ay) = caret_popup_anchor(win);
        let sel_bg = rgba_to_hsla(mix_rgba(t.accent, t.bg, 0.18));
        let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.08));
        match pop {
            EditorPopup::QuickInsert { trigger_char, query } => {
                let trig = *trigger_char;
                let items = search_quick_insert(query);
                let sel_i = win.popup_selected_idx.min(items.len().saturating_sub(1));
                let mut box_el = v_flex()
                    .id("qi-pop").test_support()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .absolute()
                    .left(px(ax))
                    .top(px(ay))
                    .w(px(320.0))
                    .max_h(px(300.0))
                    .overflow_y_scroll()
                    .p_1p5()
                    .gap_0p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgba_to_hsla(t.border))
                    .bg(rgba_to_hsla(t.bg));
                if items.is_empty() {
                    box_el = box_el.child(
                        div()
                            .id("qi-none").test_support()
                            .p_2()
                            .text_xs()
                            .text_color(rgba_to_hsla(t.text_secondary))
                            .child(win.tr("quick_insert.no_match", "No matching items").to_string()),
                    );
                }
                for (i, it) in items.into_iter().take(14).enumerate() {
                    let id = it.id;
                    let is_sel = i == sel_i;
                    let (title, sub, _cat) = quick_insert_text(&win.translations, it);
                    box_el = box_el.child(
                        h_flex()
                            .id(SharedString::from(format!("qi-{i}")))
                            .test_support()
                            .justify_between()
                            .items_center()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(if is_sel { sel_bg } else { gpui_kit::transparent_black() })
                            .hover(move |s| if is_sel { s } else { s.bg(hover_bg) })
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .w(px(24.0))
                                            .h(px(24.0))
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(rgba_to_hsla(t.border))
                                            .bg(rgba_to_hsla(t.bg_secondary))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .text_color(rgba_to_hsla(t.accent))
                                            .child(it.icon),
                                    )
                                    .child(div().text_xs().text_color(rgba_to_hsla(t.text)).child(title.to_string())),
                            )
                            .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(sub.to_string()))
                            .on_click(cx.listener(move |this, _, _w, cx| {
                                if let Some(tb) = this.manager.active_tab_mut() {
                                    apply_quick_insert(tb, id, Some(trig), now_ms());
                                }
                                this.popup_menu = None;
                                cx.notify();
                            })),
                    );
                }
                root = root.child(box_el);
            }
            EditorPopup::WikiLink { trigger_char, query } => {
                let trig = *trigger_char;
                let cands = wikilink_candidates(&win.hub.all_files, query);
                let sel_i = win.popup_selected_idx.min(cands.len().saturating_sub(1));
                let mut box_el = v_flex()
                    .id("wl-pop").test_support()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .absolute()
                    .left(px(ax))
                    .top(px(ay))
                    .w(px(280.0))
                    .max_h(px(260.0))
                    .overflow_y_scroll()
                    .p_1p5()
                    .gap_0p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgba_to_hsla(t.border))
                    .bg(rgba_to_hsla(t.bg));
                if cands.is_empty() {
                    box_el = box_el.child(
                        div()
                            .id("wl-none").test_support()
                            .p_2()
                            .text_xs()
                            .text_color(rgba_to_hsla(t.text_secondary))
                            .child(win.tr("link_suggest.no_match", "No matching files").to_string()),
                    );
                }
                for (i, (stem, _)) in cands.into_iter().take(12).enumerate() {
                    let s_ins = stem.clone();
                    let is_sel = i == sel_i;
                    box_el = box_el.child(
                        div()
                            .id(SharedString::from(format!("wl-{i}")))
                            .test_support()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(if is_sel { sel_bg } else { gpui_kit::transparent_black() })
                            .hover(move |s| if is_sel { s } else { s.bg(hover_bg) })
                            .text_xs()
                            .text_color(rgba_to_hsla(t.text))
                            .child(format!("[[{stem}]]"))
                            .on_click(cx.listener(move |this, _, _w, cx| {
                                if let Some(tb) = this.manager.active_tab_mut() {
                                    complete_wikilink(tb, trig, &s_ins, now_ms());
                                }
                                this.popup_menu = None;
                                cx.notify();
                            })),
                    );
                }
                root = root.child(box_el);
            }
            EditorPopup::ContextMenu(pos) => {
                let (cx_x, cx_y) = win.last_canvas_bounds.map(|b| (pf(pos.x) - pf(b.origin.x), pf(pos.y) - pf(b.origin.y))).unwrap_or((pf(pos.x), pf(pos.y)));
                let menu = v_flex()
                    .id("ctx-pop").test_support()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .absolute()
                    .left(px(cx_x.max(8.0)))
                    .top(px(cx_y.max(8.0)))
                    .w(px(196.0))
                    .p_1p5()
                    .gap_0p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgba_to_hsla(t.border))
                    .bg(rgba_to_hsla(t.bg))
                    .child(ctx_item("ctx-cut", win.tr("context.cut", "Cut"), false, t, cx.listener(|this, _, _, cx| { this.popup_menu = None; wysiwyg_cut(this, cx); })))
                    .child(ctx_item("ctx-cp", win.tr("context.copy", "Copy"), false, t, cx.listener(|this, _, _, cx| { this.popup_menu = None; wysiwyg_copy(this, cx); cx.notify(); })))
                    .child(ctx_item("ctx-ps", win.tr("context.paste", "Paste"), false, t, cx.listener(|this, _, _, cx| { this.popup_menu = None; wysiwyg_paste(this, cx); })))
                    .child(ctx_item("ctx-all", win.tr("context.select_all", "Select All"), false, t, cx.listener(|this, _, _, cx| { this.popup_menu = None; wysiwyg_select_all(this, cx); })))
                    .child(div().h(px(1.0)).my_0p5().bg(rgba_to_hsla(t.border)))
                    .child(ctx_item("ctx-md", win.tr("context.copy_as_markdown", "Copy as Markdown"), false, t, cx.listener(|this, _, w, cx| { this.popup_menu = None; execute_app_command(this, AppCommand::EditCopyAsMarkdown, w, cx); })))
                    .child(ctx_item("ctx-html", win.tr("context.copy_as_html", "Copy as HTML"), false, t, cx.listener(|this, _, w, cx| { this.popup_menu = None; execute_app_command(this, AppCommand::EditCopyAsHtml, w, cx); })))
                    .child(ctx_item("ctx-plain", win.tr("context.copy_as_plain", "Copy as Plain Text"), false, t, cx.listener(|this, _, w, cx| { this.popup_menu = None; execute_app_command(this, AppCommand::EditCopyAsPlain, w, cx); })))
                    .child(div().h(px(1.0)).my_0p5().bg(rgba_to_hsla(t.border)))
                    .child(ctx_item("ctx-save", win.tr("action.save", "Save"), false, t, cx.listener(|this, _, _, cx| { this.popup_menu = None; save_active_tab(this, false, now_ms()); cx.notify(); })));
                root = root.child(menu);
            }
            EditorPopup::TabContextMenu { .. } | EditorPopup::FileContextMenu { .. } => {}
        }
    }
    root
}

impl MarkPureWindow {
    /// 表格工具栏的一次操作：作用在光标当前所在的单元格上（点击那一刻重新找，
    /// 不沿用上一帧渲染时记下的坐标）。
    fn table_tool(&mut self, tool: TableTool, cx: &mut Context<Self>) {
        let applied = self.manager.active_tab_mut().is_some_and(|tab| {
            tab.note_selection_before_edit();
            let pos = tab.selection.primary_position().unwrap_or(0);
            table_cell_at(tab, pos).is_some_and(|cell| apply_table_tool(tab, cell, tool, now_ms()))
        });
        if applied {
            self.caret_seen = None;
        }
        cx.notify();
    }
}

fn caret_popup_anchor(win: &MarkPureWindow) -> (f32, f32) {
    if let (Some(c), Some(b)) = (win.last_caret_screen, win.last_canvas_bounds) {
        let x = (c.x - pf(b.origin.x)).clamp(16.0, (pf(b.size.width) - 340.0).max(16.0));
        let y = (c.y + c.h + 6.0 - pf(b.origin.y)).clamp(16.0, (pf(b.size.height) - 240.0).max(16.0));
        return (x, y);
    }
    (48.0, 56.0)
}

impl EntityInputHandler for MarkPureWindow {
    fn text_for_range(&mut self, range: Range<usize>, adjusted_range: &mut Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<Self>) -> Option<String> {
        let tab = self.manager.active_tab()?;
        let c0 = tab.document.utf16_to_char(range.start);
        let c1 = tab.document.utf16_to_char(range.end);
        *adjusted_range = Some(tab.document.char_to_utf16(c0)..tab.document.char_to_utf16(c1));
        Some(tab.document.rope().slice(c0..c1).to_string())
    }

    fn selected_text_range(&mut self, _ignore_disabled_input: bool, _window: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let tab = self.manager.active_tab()?;
        let r = tab.selection.primary()?;
        let u0 = tab.document.char_to_utf16(r.from());
        let u1 = tab.document.char_to_utf16(r.to());
        Some(UTF16Selection { range: u0..u1, reversed: r.head < r.anchor })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        let tab = self.manager.active_tab()?;
        let pre = tab.ime_preedit.as_ref()?;
        let pos = tab.selection.primary_position()?;
        let u0 = tab.document.char_to_utf16(pos);
        Some(u0..(u0 + pre.encode_utf16().count()))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.manager.active_tab_mut() {
            tab.ime_preedit = None;
        }
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.manager.active_tab_mut() {
            // 组字中的预编辑文本只存在于排版覆写里，没有写进文档；系统上屏时
            // 带的「被标记区间」指的是那段预编辑，不能拿它去删文档里的真实内容。
            // 回归：`AB` 中间用输入法上屏一个「中」得到 `A中`，吞掉了后面的 `B`。
            let composing = tab.ime_preedit.is_some();
            tab.ime_preedit = None;
            if let Some(r) = range.filter(|_| !composing) {
                tab.note_selection_before_edit();
                let c0 = tab.document.utf16_to_char(r.start);
                let c1 = tab.document.utf16_to_char(r.end);
                tab.document.replace(c0, c1, text);
                tab.selection = Selection::single(c0 + text.chars().count());
                tab.commit_snapshot(now_ms());
            } else {
                // 落在当前选区 / 光标处；输入法上屏不做自动配对。
                mp_editor::live_ops::insert_text_with_options(tab, text, false, now_ms());
            }
        }
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(&mut self, _range: Option<Range<usize>>, new_text: &str, _new_sel: Option<Range<usize>>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.manager.active_tab_mut() {
            tab.ime_preedit = if new_text.is_empty() { None } else { Some(new_text.to_string()) };
        }
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(&mut self, range_utf16: Range<usize>, element_bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let tab = self.manager.active_tab()?;
        let c0 = tab.document.utf16_to_char(range_utf16.start);
        let b0 = tab.document.char_to_byte(c0);
        let (x, y, h) = self.laid_doc.byte_to_point(b0)?;
        Some(Bounds::new(
            gpui_kit::point(px(pf(element_bounds.origin.x) + x), px(pf(element_bounds.origin.y) - tab.scroll_y + y)),
            gpui_kit::size(px(4.0), px(h)),
        ))
    }

    fn character_index_for_point(&mut self, pt: Point<Pixels>, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let bounds = self.last_canvas_bounds?;
        let tab = self.manager.active_tab()?;
        let (dx, dy) = screen_pt_to_doc(pt, bounds, tab.scroll_y);
        let b = self.laid_doc.point_to_byte(dx, dy)?;
        let c = tab.document.byte_to_char(b);
        Some(tab.document.char_to_utf16(c))
    }
}
