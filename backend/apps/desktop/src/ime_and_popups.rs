//! WYSIWYG 浮动格式化/图片/表格气泡、光标锚定 `/` `@` `[[` 自动补全弹层、编辑器右键菜单及原生输入法 (`EntityInputHandler`)。

pub use crate::context_menus::render_global_context_menu;
use crate::commands_exec::{
    execute_app_command, save_active_tab, wysiwyg_copy, wysiwyg_cut, wysiwyg_paste,
    wysiwyg_select_all,
};
use crate::context_menus::ctx_item;
use crate::i18n_helpers::quick_insert_text;
use crate::state::{EditorPopup, MarkPureWindow, ModalKind, now_ms};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::ui_chrome::icon_btn;
use crate::wysiwyg_canvas::{pf, screen_pt_to_doc};
use gpui_kit::{
    Bounds, Context, EntityInputHandler, InteractiveElement as _, ParentElement as _, Pixels,
    Point, SharedString, StatefulInteractiveElement as _, Styled, UTF16Selection, Window,
    component::{button::{Button, ButtonVariants as _}, h_flex, v_flex},
    div, px,
};
use gpui_kit::TestSupportExt as _;

use markdown::TableOpType;
use markdown::ast::ImageAlign;
use mp_editor::{
    AppCommand, apply_quick_insert, apply_table_op, search_quick_insert, toggle_inline_wrap,
    update_image_attrs, wikilink_candidates,
};
use mt_core::selection::Selection;
use std::ops::Range;

pub fn attach_floating_overlays(
    mut root: gpui_kit::Div,
    win: &MarkPureWindow,
    cx: &mut Context<MarkPureWindow>,
) -> gpui_kit::Div {
    let t = &win.cached_resolved_theme;
    // 1. 选区浮动格式条（全 SVG 图标）
    if let Some(tab) = win.manager.active_tab()
        && tab.selection.primary().is_some_and(|r| !r.is_empty())
    {
        root = root.child(
            h_flex()
                .id("sel-toolbar").test_support()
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
                .child(icon_btn("sb-b", "bold", win.tr("toolbar.bold", "Bold"), false, t, cx.listener(|this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { toggle_inline_wrap(tb, "**", now_ms()); } cx.notify(); })))
                .child(icon_btn("sb-i", "italic", win.tr("toolbar.italic", "Italic"), false, t, cx.listener(|this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { toggle_inline_wrap(tb, "*", now_ms()); } cx.notify(); })))
                .child(icon_btn("sb-c", "code", win.tr("toolbar.inline_code", "Code"), false, t, cx.listener(|this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { toggle_inline_wrap(tb, "`", now_ms()); } cx.notify(); })))
                .child(icon_btn("sb-s", "strikethrough", win.tr("toolbar.strikethrough", "Strike"), false, t, cx.listener(|this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { toggle_inline_wrap(tb, "~~", now_ms()); } cx.notify(); })))
                .child(icon_btn("sb-h", "highlighter", win.tr("toolbar.highlight", "Highlight"), false, t, cx.listener(|this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { toggle_inline_wrap(tb, "==", now_ms()); } cx.notify(); })))
                .child(icon_btn("sb-l", "link", win.tr("dialog.insert_link", "Insert Link"), false, t, cx.listener(|this, _, w, cx| { this.modal_query_input.update(cx, |s, cx| { s.set_value("https://", w, cx); s.focus(w, cx); }); this.active_modal = Some(ModalKind::LinkPrompt); cx.notify(); }))),
        );
    }

    // 2. 图片浮动对齐与尺寸调整栏
    if let Some(range) = win.active_image_hit.clone() {
        let (r1, r2, r3, r4, r5) = (range.clone(), range.clone(), range.clone(), range.clone(), range);
        root = root.child(
            h_flex()
                .id("img-toolbar").test_support()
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

    // 3. 表格浮动增删行列栏
    if let Some((range, row, col)) = win.active_table_hit.clone() {
        let (r1, r2, r3, r4) = (range.clone(), range.clone(), range.clone(), range);
        root = root.child(
            h_flex()
                .id("tbl-toolbar").test_support()
                .absolute()
                .top(px(52.0))
                .right(px(20.0))
                .gap_1()
                .px_2()
                .py_1()
                .rounded_lg()
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .bg(rgba_to_hsla(t.bg_secondary))
                .child(Button::new("tb-ar").secondary().compact().label(win.tr("table.add_row", "+Row").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { apply_table_op(tb, r1.clone(), &TableOpType::InsertRowAfter { row_idx: row }, now_ms()); } cx.notify(); })))
                .child(Button::new("tb-ac").secondary().compact().label(win.tr("table.add_col", "+Col").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { apply_table_op(tb, r2.clone(), &TableOpType::InsertColumnAfter { col_idx: col }, now_ms()); } cx.notify(); })))
                .child(Button::new("tb-dr").danger().compact().label(win.tr("table.del_row", "-Row").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { apply_table_op(tb, r3.clone(), &TableOpType::DeleteRow { row_idx: row }, now_ms()); } cx.notify(); })))
                .child(Button::new("tb-dc").danger().compact().label(win.tr("table.del_col", "-Col").to_string()).on_click(cx.listener(move |this, _, _, cx| { if let Some(tb) = this.manager.active_tab_mut() { apply_table_op(tb, r4.clone(), &TableOpType::DeleteColumn { col_idx: col }, now_ms()); } cx.notify(); }))),
        );
    }

    // 4. 光标锚定的 `/` `@` `[[` 补全与编辑器右键菜单
    if let Some(pop) = &win.popup_menu {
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
                for (i, it) in items.into_iter().take(14).enumerate() {
                    let id = it.id;
                    let is_sel = i == sel_i;
                    let (title, sub, _cat) = quick_insert_text(&win.translations, it);
                    box_el = box_el.child(
                        h_flex()
                            .id(SharedString::from(format!("qi-{i}")))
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
                    box_el = box_el.child(div().p_2().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("link_suggest.no_match", "No matching files").to_string()));
                }
                for (i, (stem, _)) in cands.into_iter().take(12).enumerate() {
                    let s_ins = stem.clone();
                    let is_sel = i == sel_i;
                    box_el = box_el.child(
                        div()
                            .id(SharedString::from(format!("wl-{i}")))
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
                                    let head = tb.selection.primary_position().unwrap_or(trig);
                                    tb.document.replace(trig, head, &format!("[[{s_ins}]]"));
                                    tb.selection = Selection::single(trig + s_ins.chars().count() + 4);
                                    tb.commit_snapshot(now_ms());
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
            tab.ime_preedit = None;
            if let Some(r) = range {
                let c0 = tab.document.utf16_to_char(r.start);
                let c1 = tab.document.utf16_to_char(r.end);
                tab.document.replace(c0, c1, text);
                tab.selection = Selection::single(c0 + text.chars().count());
                tab.commit_snapshot(now_ms());
            } else {
                mp_editor::insert_inline_text(tab, text, now_ms());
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
