//! 主编辑视图区：空状态欢迎页、本地化 Find/Replace 栏、WYSIWYG GPU 画布（支持拖选/双击/Shift 选区/列选）、可调分屏与图片层。

use crate::empty_state::render_empty_state;
use crate::i18n_helpers::default_ui_font;
use crate::ime_and_popups::attach_floating_overlays;
use crate::state::{DividerKind, EditorPopup, MarkPureWindow, ModalKind, now_ms};
use crate::theme_bridge::rgba_to_hsla;
use crate::ui_chrome::{mini_icon_btn, v_resize_handle};
use crate::wysiwyg_canvas::{paint_wysiwyg_document, pf, screen_pt_to_doc};
use gpui_kit::{
    ClipboardItem, Context, ElementInputHandler, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, ScrollDelta, ScrollEvent,
    SharedString, Styled, Window, canvas,
    component::{button::{Button, ButtonVariants as _}, h_flex, input::{Editor, Input}, v_flex},
    div, img, px,
};
use gpui_kit::TestSupportExt as _;

use mp_editor::{ViewMode, apply_column_selection, wikilink_candidates};
use mp_typeset::HitKind;
use mt_core::selection::{ColumnLineSample, Selection, SelectionRange};
use std::path::{Path, PathBuf};

pub fn render_editor_pane(
    win: &mut MarkPureWindow,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) -> impl IntoElement {
    let t = win.cached_resolved_theme.clone();
    let mut root = v_flex().flex_1().h_full().bg(rgba_to_hsla(t.bg)).relative();

    if win.manager.tabs.is_empty() {
        return root.child(render_empty_state(win, cx));
    }

    if win.find_open {
        root = root.child(render_find_bar(win, cx));
    }

    match win.view_mode() {
        ViewMode::Source => {
            // 多行编辑器外框默认 h_auto，会塌缩到 rows(2) 行的最小高度；
            // 父容器高度是确定的，这里显式撑满。
            root = root.child(
                div()
                    .flex_1()
                    .h_full()
                    .p_2()
                    .child(Editor::new(&win.source_editor).h_full()),
            );
        }
        ViewMode::Split => {
            let ratio = win.manager.active_tab().map(|tb| tb.split_ratio.clamp(0.25, 0.75)).unwrap_or(0.5);
            let wysiwyg = render_wysiwyg_stage(win, false, window, cx);
            root = root.child(
                h_flex()
                    .flex_1()
                    .h_full()
                    .child(
                    div()
                        .flex_grow(ratio)
                        .flex_basis(px(0.0))
                        .h_full()
                        .p_2()
                        .child(Editor::new(&win.source_editor).h_full()),
                    )
                    .child(v_resize_handle(
                        "split-pane-resize",
                        win.dragging_divider == Some(DividerKind::SplitPane),
                        &t,
                        cx.listener(|this, _: &MouseDownEvent, _w, cx| {
                            this.dragging_divider = Some(DividerKind::SplitPane);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex_grow(1.0 - ratio)
                            .flex_basis(px(0.0))
                            .h_full()
                            .child(wysiwyg),
                    ),
            );
        }
        ViewMode::Wysiwyg => {
            root = root.child(render_wysiwyg_stage(win, false, window, cx));
        }
        ViewMode::Preview => {
            root = root.child(render_wysiwyg_stage(win, true, window, cx));
        }
    }

    root = attach_floating_overlays(root, win, cx);
    root
}

fn render_find_bar(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let total = win.find_matches.len();
    let cur = if total == 0 { 0 } else { (win.find_index % total) + 1 };
    h_flex()
        .gap_2()
        .px_3()
        .py_1p5()
        .items_center()
        .bg(rgba_to_hsla(t.bg_secondary))
        .border_b_1()
        .border_color(rgba_to_hsla(t.border))
        .child(div().w(px(196.0)).child(Input::new(&win.find_input)))
        .child(div().w(px(176.0)).child(Input::new(&win.replace_input)))
        .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(format!("{cur}/{total}")))
        .child(Button::new("find-prev").secondary().compact().label(win.tr("search.previous", "Prev").to_string()).on_click(cx.listener(|this, _, _w, cx| {
            jump_find_match(this, -1);
            cx.notify();
        })))
        .child(Button::new("find-next").secondary().compact().label(win.tr("search.next", "Next").to_string()).on_click(cx.listener(|this, _, _w, cx| {
            jump_find_match(this, 1);
            cx.notify();
        })))
        .child(Button::new("find-repl").secondary().compact().label(win.tr("search.replace_all", "Replace All").to_string()).on_click(cx.listener(|this, _, w, cx| {
            let q = this.find_input.read(cx).value().to_string();
            let r = this.replace_input.read(cx).value().to_string();
            if !q.is_empty() {
                if let Some(tab) = this.manager.active_tab_mut() {
                    let cur_txt = tab.document.text_normalized();
                    tab.document.set_content(&cur_txt.replace(&q, &r));
                    tab.commit_snapshot(now_ms());
                }
                this.sync_source_editor_from_tab(w, cx);
                this.refresh_find_matches(cx);
            }
        })))
        .child(mini_icon_btn("find-close", "x", win.tr("search.close_tooltip", "Close"), false, t, cx.listener(|this, _, _w, cx| {
            this.find_open = false;
            cx.notify();
        })))
}

fn jump_find_match(win: &mut MarkPureWindow, delta: isize) {
    if win.find_matches.is_empty() {
        return;
    }
    let len = win.find_matches.len() as isize;
    win.find_index = (win.find_index as isize + delta).rem_euclid(len) as usize;
    let (f, t_pos) = win.find_matches[win.find_index];
    if let Some(tab) = win.manager.active_tab_mut() {
        tab.selection = Selection {
            ranges: vec![SelectionRange::new(f, t_pos)],
            primary_index: 0,
        };
        let b = tab.document.char_to_byte(f);
        if let Some((_, y, _)) = win.laid_doc.byte_to_point(b) {
            tab.scroll_y = (y - 140.0).max(0.0);
        }
    }
}

fn select_word_at(tab: &mut mp_editor::TabSession, pos: usize) {
    let text = tab.document.text_normalized();
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let idx = pos.min(chars.len().saturating_sub(1));
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if !is_word(chars[idx]) {
        tab.selection = Selection::single(pos.min(chars.len()));
        return;
    }
    let mut start = idx;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    tab.selection = Selection {
        ranges: vec![SelectionRange::new(start, end)],
        primary_index: 0,
    };
}

fn render_wysiwyg_stage(
    win: &MarkPureWindow,
    read_only: bool,
    _window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) -> gpui_kit::AnyElement {
    let entity = cx.entity().clone();
    let focus_handle = win.focus_handle.clone();
    let entity_canvas = entity.clone();

    let stage_canvas = canvas(
        move |bounds, window, cx| {
            entity_canvas.update(cx, |this, _| {
                this.last_canvas_bounds = Some(bounds);
                this.relayout_active_tab(pf(bounds.size.width), window);
            });
        },
        move |bounds, _, window, cx| {
            window.handle_input(&focus_handle, ElementInputHandler::new(bounds, entity.clone()), cx);
            let _ = entity.update(cx, |this, cx| {
                let tab = this.manager.active_tab().cloned()?;
                let ui_fam = default_ui_font().to_string();
                let mono_fam = this.config.editor.font_family.clone();
                let paint_out = paint_wysiwyg_document(
                    bounds,
                    tab.scroll_y,
                    &mut this.laid_doc,
                    &tab,
                    &this.cached_resolved_theme,
                    &ui_fam,
                    &mono_fam,
                    this.focus_mode,
                    this.config.vim_mode && !read_only,
                    &this.spell_errors,
                    this.hovered_block,
                    window,
                    cx,
                );
                this.last_paint_hits = paint_out.hits.clone();
                this.last_images = paint_out.images.clone();
                this.last_caret_screen = paint_out.caret_screen_rect;
                Some(paint_out)
            });
        },
    )
    .size_full();

    let base_dir = win
        .manager
        .active_tab()
        .and_then(|t| t.document.path())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .or_else(|| win.config.get_active_workspace_root().map(|r| PathBuf::from(&r.path)));

    let mut wrapper = div()
        .id("wysiwyg-stage").test_support()
        .flex_1()
        .h_full()
        .relative()
        .overflow_hidden()
        .cursor_text()
        .child(stage_canvas)
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, w, cx| {
            this.focus_handle.focus(w, cx);
            this.popup_menu = None;
            this.active_image_hit = None;
            this.active_table_hit = None;
            let Some(bounds) = this.last_canvas_bounds else { return; };
            let px_pt = (pf(ev.position.x), pf(ev.position.y));
            for hit in &this.last_paint_hits.clone() {
                if hit.screen_rect.contains(px_pt.0, px_pt.1)
                    && handle_hit_action(this, hit.kind.clone(), w, cx)
                {
                    cx.notify();
                    return;
                }
            }
            let scroll = this.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0);
            let (dx, dy) = screen_pt_to_doc(ev.position, bounds, scroll);
            if ev.modifiers.alt && !read_only {
                this.column_drag_start = Some(ev.position);
                this.drag_select_anchor = None;
            }
            if let Some(byte) = this.laid_doc.point_to_byte(dx, dy)
                && let Some(tab) = this.manager.active_tab_mut()
            {
                let ch = tab.document.byte_to_char(byte);
                if ev.click_count >= 2 && !ev.modifiers.alt {
                    select_word_at(tab, ch);
                    this.drag_select_anchor = None;
                } else if ev.modifiers.shift {
                    let anchor = tab.selection.primary().map(|r| r.anchor).unwrap_or(ch);
                    tab.selection = Selection {
                        ranges: vec![SelectionRange::new(anchor, ch)],
                        primary_index: 0,
                    };
                    this.drag_select_anchor = Some(anchor);
                } else {
                    tab.selection = Selection::single(ch);
                    if !ev.modifiers.alt {
                        this.drag_select_anchor = Some(ch);
                    }
                }
            }
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, _w, cx| {
            this.popup_menu = Some(EditorPopup::ContextMenu(ev.position));
            cx.notify();
        }))
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _w, cx| {
            let Some(bounds) = this.last_canvas_bounds else { return; };
            let scroll = this.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0);
            let (dx, dy) = screen_pt_to_doc(ev.position, bounds, scroll);

            // 更新悬停块索引
            let new_hover = this.laid_doc.tops.iter().enumerate().find_map(|(i, &top)| {
                let h = this.laid_doc.blocks.get(i).map(|b| b.height).unwrap_or(0.0);
                (dy >= top && dy <= top + h).then_some(i)
            });
            if new_hover != this.hovered_block {
                this.hovered_block = new_hover;
                cx.notify();
            }

            if let Some(start_pt) = this.column_drag_start {
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.column_drag_start = None;
                    return;
                }
                let (x1, y1) = screen_pt_to_doc(start_pt, bounds, scroll);
                let (top_y, bot_y) = (y1.min(dy), y1.max(dy));
                let (left_x, right_x) = (x1.min(dx), x1.max(dx));
                let mut samples = Vec::new();
                let mut y = top_y;
                while y <= bot_y + 1.0 && samples.len() < 64 {
                    if let (Some(b1), Some(b2)) = (this.laid_doc.point_to_byte(left_x, y), this.laid_doc.point_to_byte(right_x, y))
                        && let Some(tab) = this.manager.active_tab()
                    {
                        samples.push(ColumnLineSample {
                            left_char: tab.document.byte_to_char(b1),
                            right_char: tab.document.byte_to_char(b2),
                            inside_atomic_block: false,
                        });
                    }
                    y += 24.0;
                }
                if let Some(tab) = this.manager.active_tab_mut() {
                    apply_column_selection(tab, &samples);
                }
                cx.notify();
            } else if let Some(anchor) = this.drag_select_anchor {
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.drag_select_anchor = None;
                    return;
                }
                if let Some(byte) = this.laid_doc.point_to_byte(dx, dy)
                    && let Some(tab) = this.manager.active_tab_mut()
                {
                    let head = tab.document.byte_to_char(byte);
                    tab.selection = Selection {
                        ranges: vec![SelectionRange::new(anchor, head)],
                        primary_index: 0,
                    };
                    cx.notify();
                }
            }
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _w, _cx| {
            this.column_drag_start = None;
            this.drag_select_anchor = None;
        }))
        .on_scroll(cx.listener(|this, ev: &ScrollEvent, _w, cx| {
            let dy = match ev.delta {
                ScrollDelta::Pixels(p) => -pf(p.y),
                ScrollDelta::Lines(l) => -l.y * 32.0,
            };
            let view_h = this.last_canvas_bounds.map(|b| pf(b.size.height)).unwrap_or(600.0);
            let max_s = (this.laid_doc.total_height - view_h).max(0.0);
            if let Some(tab) = this.manager.active_tab_mut() {
                tab.scroll_y = (tab.scroll_y + dy).clamp(0.0, max_s);
            }
            cx.notify();
        }))
        .on_drop::<gpui_kit::ExternalPaths>(cx.listener(|this, paths: &gpui_kit::ExternalPaths, w, cx| {
            for p in paths.paths() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg") {
                    if let Ok(bytes) = std::fs::read(p)
                        && let Some(root) = this.config.get_active_workspace_root()
                    {
                        let assets_dir = PathBuf::from(&root.path).join(".assets").join("images");
                        let _ = std::fs::create_dir_all(&assets_dir);
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("image.png");
                        let dest = assets_dir.join(name);
                        if std::fs::write(&dest, &bytes).is_ok()
                            && let Some(t) = this.manager.active_tab_mut()
                        {
                            mp_editor::insert_inline_text(t, &format!("![](.assets/images/{name})"), now_ms());
                        }
                    }
                } else {
                    crate::commands_exec::open_path_in_manager(this, p, w, cx);
                }
            }
            cx.notify();
        }));

    for (i, im) in win.last_images.iter().enumerate() {
        let src_rect = im.screen_rect;
        if let Some(bounds) = win.last_canvas_bounds {
            let rel_x = src_rect.x - pf(bounds.origin.x);
            let rel_y = src_rect.y - pf(bounds.origin.y);
            let img_el = if im.url.starts_with("http://") || im.url.starts_with("https://") {
                img(im.url.clone())
            } else {
                let p = Path::new(&im.url);
                let resolved = if p.is_absolute() {
                    p.to_path_buf()
                } else if let Some(ref b) = base_dir {
                    b.join(p)
                } else {
                    p.to_path_buf()
                };
                img(resolved)
            };
            wrapper = wrapper.child(
                div()
                    .id(SharedString::from(format!("wysiwyg-img-{i}")))
                    .absolute()
                    .left(px(rel_x))
                    .top(px(rel_y))
                    .w(px(src_rect.w))
                    .h(px(src_rect.h))
                    .child(img_el.size_full()),
            );
        }
    }

    wrapper.into_any_element()
}

fn handle_hit_action(
    win: &mut MarkPureWindow,
    kind: HitKind,
    w: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) -> bool {
    match kind {
        HitKind::Checkbox { source_byte, .. } => {
            if let Some(t) = win.manager.active_tab_mut() {
                t.toggle_checkbox_at(source_byte, now_ms());
            }
            true
        }
        HitKind::HeadingFold(bi) => {
            if let Some(t) = win.manager.active_tab_mut() {
                if !t.folded_headings.remove(&bi) {
                    t.folded_headings.insert(bi);
                }
                win.layout_cache.clear();
            }
            true
        }
        HitKind::Image(range) => {
            win.active_image_hit = Some(range);
            true
        }
        HitKind::TableCell { block_index, row, col } => {
            if let Some(tab) = win.manager.active_tab()
                && let Some(range) = tab.parsed.ranges.get(block_index).cloned()
            {
                win.active_table_hit = Some((range, row, col));
            }
            true
        }
        HitKind::DiagramZoom(src) => {
            win.diagram_zoom_scale = 1.0;
            win.active_modal = Some(ModalKind::DiagramZoom(src));
            true
        }
        HitKind::CodeCopy(code) => {
            cx.write_to_clipboard(ClipboardItem::new_string(code));
            win.status_message = Some(win.tr("status.copied_code", "Copied code block").to_string());
            true
        }
        HitKind::WikiLink(target) => {
            let cands = wikilink_candidates(&win.hub.all_files, &target);
            if let Some((_, p)) = cands.first() {
                crate::commands_exec::open_path_in_manager(win, Path::new(p), w, cx);
            }
            true
        }
        HitKind::Link(url) => {
            if let Some(rest) = url.strip_prefix("#block:") {
                if let Ok(bi) = rest.parse::<usize>()
                    && let (Some(&y), Some(tab)) = (win.laid_doc.tops.get(bi), win.manager.active_tab_mut())
                {
                    tab.scroll_y = (y - 16.0).max(0.0);
                }
            } else if url.starts_with("http") {
                cx.open_url(&url);
            }
            true
        }
        HitKind::Tag(_) => {
            win.inspector_tab = Some(crate::state::InspectorTab::Tags);
            true
        }
    }
}
