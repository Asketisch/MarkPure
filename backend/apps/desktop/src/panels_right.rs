//! 右侧可拖拽检视面板：标签头、Outline 大纲（过滤/深度/插目录）、Tags 标签树与 Backlinks 反链卡片。

use crate::commands_exec::execute_app_command;
use crate::panels_right_extra::{render_search_tab, render_undo_tree_tab};
use crate::state::{DividerKind, InspectorTab, MarkPureWindow, now_ms};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::ui_chrome::{mini_icon_btn, svg_icon, v_resize_handle};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, Window,
    component::{Sizable as _, h_flex, input::Input, v_flex},
    div, px,
};
use gpui_kit::TestSupportExt as _;

use mp_editor::AppCommand;
use std::path::Path;

pub fn render_right_inspector(
    win: &MarkPureWindow,
    tab_kind: InspectorTab,
    _window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let tabs = [
        (InspectorTab::Outline, "list-tree", win.tr("outline.title", "Outline")),
        (InspectorTab::Tags, "tags", win.tr("tag_pane.title", "Tags")),
        (InspectorTab::Backlinks, "link-2", win.tr("backlinks_pane.title", "Backlinks")),
        (InspectorTab::UndoTree, "git-branch", win.tr("undoTree.panel.title", "Undo")),
        (InspectorTab::Search, "search", win.tr("action.search", "Search")),
    ];
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));

    let mut tab_row = h_flex().id("insp-tab-strip").test_support().gap_0p5().items_center().flex_1();
    for (idx, (kind, icon_name, lbl)) in tabs.into_iter().enumerate() {
        let act = kind == tab_kind;
        if act {
            let bg = rgba_to_hsla(mix_rgba(t.accent, t.bg_secondary, 0.2));
            let fg = rgba_to_hsla(t.accent);
            tab_row = tab_row.child(
                h_flex()
                    .id(SharedString::from(format!("insp-tab-{idx}")))
                    .px_2()
                    .py_1()
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .text_xs()
                    .cursor_pointer()
                    .bg(bg)
                    .text_color(fg)
                    .child(svg_icon(icon_name, 13.0, fg))
                    .child(lbl.to_string())
                    .on_click(cx.listener(move |this, _, _w, cx| {
                        this.inspector_tab = Some(kind);
                        cx.notify();
                    })),
            );
        } else {
            tab_row = tab_row.child(mini_icon_btn(
                SharedString::from(format!("insp-tab-{idx}")),
                icon_name,
                lbl,
                false,
                t,
                cx.listener(move |this, _, _w, cx| {
                    this.inspector_tab = Some(kind);
                    cx.notify();
                }),
            ));
        }
    }
    let _ = hover_bg;

    let header = h_flex()
        .px_2()
        .py_1()
        .gap_1()
        .items_center()
        .justify_between()
        .border_b_1()
        .border_color(rgba_to_hsla(t.border))
        .child(tab_row)
        .child(mini_icon_btn(
            "insp-close",
            "x",
            win.tr("inspector.close", "Close Panel"),
            false,
            t,
            cx.listener(|this, _, _w, cx| {
                this.inspector_tab = None;
                cx.notify();
            }),
        ));

    let body: gpui_kit::AnyElement = match tab_kind {
        InspectorTab::Outline => render_outline_tab(win, cx).into_any_element(),
        InspectorTab::Tags => render_tags_tab(win, cx).into_any_element(),
        InspectorTab::Backlinks => render_backlinks_tab(win, cx).into_any_element(),
        InspectorTab::UndoTree => render_undo_tree_tab(win, cx).into_any_element(),
        InspectorTab::Search => render_search_tab(win, cx).into_any_element(),
    };

    let panel = v_flex()
        .w(px(win.inspector_width))
        .h_full()
        .bg(rgba_to_hsla(t.bg_secondary))
        .child(header)
        .child(div().id("insp-body").test_support().flex_1().overflow_y_scroll().child(body));

    h_flex()
        .h_full()
        .child(v_resize_handle(
            "right-insp-resize",
            win.dragging_divider == Some(DividerKind::RightInspector),
            t,
            cx.listener(|this, _: &MouseDownEvent, _w, cx| {
                this.dragging_divider = Some(DividerKind::RightInspector);
                cx.notify();
            }),
        ))
        .child(panel)
}

fn render_outline_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let q = win.outline_filter_input.read(cx).value().to_string().to_ascii_lowercase();
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let active_bg = rgba_to_hsla(mix_rgba(t.accent, t.bg_secondary, 0.16));

    let caret_byte = win
        .manager
        .active_tab()
        .and_then(|tb| tb.selection.primary_position().map(|c| tb.document.char_to_byte(c)))
        .unwrap_or(0);
    let active_heading_idx = win
        .laid_doc
        .outline
        .iter()
        .enumerate()
        .rev()
        .find(|(_, e)| e.source_byte <= caret_byte)
        .map(|(i, _)| i);

    let depths = [
        (2u8, win.tr("outline.depth.h1_h2", "H1–H2")),
        (3u8, win.tr("outline.depth.h1_h3", "H1–H3")),
        (6u8, win.tr("outline.depth.all", "All")),
    ];
    let mut chips = h_flex().gap_1();
    for (d, lbl) in depths {
        let act = win.outline_max_depth == d;
        chips = chips.child(
            div()
                .id(SharedString::from(format!("out-d-{d}")))
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .text_xs()
                .cursor_pointer()
                .bg(rgba_to_hsla(if act { mix_rgba(t.accent, t.bg_secondary, 0.2) } else { t.bg }))
                .text_color(rgba_to_hsla(if act { t.accent } else { t.text_secondary }))
                .child(lbl.to_string())
                .on_click(cx.listener(move |this, _, _w, cx| {
                    this.outline_max_depth = d;
                    cx.notify();
                })),
        );
    }
    let depth_bar = h_flex().gap_1().items_center().justify_between().child(chips).child(mini_icon_btn(
        "out-ins-toc",
        "list",
        win.tr("outline.insert_toc_tooltip", "Insert TOC at cursor"),
        false,
        t,
        cx.listener(|this, _, w, cx| execute_app_command(this, AppCommand::InsertToc, w, cx)),
    ));

    let mut list = v_flex()
        .p_2()
        .gap_1p5()
        .child(Input::new(&win.outline_filter_input).small())
        .child(depth_bar);

    let filtered: Vec<_> = win
        .laid_doc
        .outline
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.level <= win.outline_max_depth && (q.is_empty() || e.text.to_ascii_lowercase().contains(&q))
        })
        .collect();

    if filtered.is_empty() {
        return list.child(
            div()
                .py_4()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("outline.no_headings", "No headings").to_string()),
        );
    }

    for (orig_i, entry) in filtered {
        let y_target = entry.y_top;
        let sb = entry.source_byte;
        let indent = (entry.level.saturating_sub(1) as f32) * 12.0;
        let is_act = active_heading_idx == Some(orig_i);
        let fg = if is_act { t.accent } else if entry.level <= 2 { t.text } else { t.text_secondary };
        list = list.child(
            h_flex()
                .id(SharedString::from(format!("outline-item-{orig_i}")))
                .pl(px(8.0 + indent))
                .pr_2()
                .py_1()
                .gap_1p5()
                .items_center()
                .rounded_md()
                .cursor_pointer()
                .bg(if is_act { active_bg } else { gpui_kit::transparent_black() })
                .hover(move |s| if is_act { s } else { s.bg(hover_bg) })
                .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary.with_alpha(0.65))).child(format!("H{}", entry.level)))
                .child(div().text_xs().truncate().text_color(rgba_to_hsla(fg)).child(entry.text.clone()))
                .on_click(cx.listener(move |this, _, _w, cx| {
                    if let Some(tab) = this.manager.active_tab_mut() {
                        tab.scroll_y = (y_target - 24.0).max(0.0);
                        let c = tab.document.byte_to_char(sb);
                        tab.selection = mt_core::selection::Selection::single(c);
                    }
                    cx.notify();
                })),
        );
    }
    list
}

fn render_tags_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let mut list = v_flex().p_2().gap_1p5();
    if win.hub.tags.is_empty() {
        return list.child(div().py_4().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("tag_pane.empty", "No tags found").to_string()));
    }
    for (tag, occs) in &win.hub.tags {
        let mut group = v_flex().gap_0p5().child(
            h_flex()
                .justify_between()
                .items_center()
                .px_1p5()
                .py_0p5()
                .child(div().text_xs().text_color(rgba_to_hsla(t.accent)).child(format!("#{tag}")))
                .child(div().px_1p5().rounded_full().bg(rgba_to_hsla(t.bg)).text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(occs.len().to_string())),
        );
        for (oi, occ) in occs.iter().take(6).enumerate() {
            let p = occ.file.clone();
            let line_num = occ.line;
            let name = Path::new(&p).file_name().and_then(|s| s.to_str()).unwrap_or(&p).to_string();
            group = group.child(
                div()
                    .id(SharedString::from(format!("tag-{tag}-{oi}")))
                    .pl_3()
                    .pr_2()
                    .py_0p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .text_xs()
                    .text_color(rgba_to_hsla(t.text_secondary))
                    .child(format!("{name}:{line_num}"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.manager.open_file(Path::new(&p), None, this.config.editor.soft_breaks, now_ms()).is_ok() {
                            if let Some(tab) = this.manager.active_tab_mut() {
                                let ch = tab.document.line_to_char(line_num.saturating_sub(1));
                                tab.selection = mt_core::selection::Selection::single(ch);
                            }
                            this.sync_source_editor_from_tab(w, cx);
                            cx.notify();
                        }
                    })),
            );
        }
        list = list.child(group);
    }
    list
}

fn render_backlinks_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.06));
    let mut list = v_flex().p_2().gap_1p5();
    let target = win
        .manager
        .active_tab()
        .and_then(|tb| tb.document.path())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if target.is_empty() {
        return list.child(div().py_4().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("backlinks_pane.no_active_page", "Open a document to see backlinks").to_string()));
    }
    let stem = Path::new(&target).file_stem().and_then(|s| s.to_str()).unwrap_or(&target);
    list = list.child(div().text_xs().text_color(rgba_to_hsla(t.accent)).child(format!("[[{stem}]]")));

    let hits = win.hub.find_backlinks(&target);
    if hits.is_empty() {
        return list.child(div().py_3().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("backlinks_pane.empty", "No backlinks").to_string()));
    }
    for (i, h) in hits.iter().enumerate() {
        let p = h.source_file.clone();
        let line_num = h.line;
        let fname = Path::new(&p).file_name().and_then(|s| s.to_str()).unwrap_or(&p).to_string();
        list = list.child(
            v_flex()
                .id(SharedString::from(format!("bl-{i}")))
                .p_2()
                .gap_1()
                .rounded_md()
                .bg(rgba_to_hsla(t.bg))
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().text_xs().text_color(rgba_to_hsla(t.accent)).child(fname))
                        .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(format!("L{line_num}"))),
                )
                .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(h.snippet.clone()))
                .on_click(cx.listener(move |this, _, w, cx| {
                    if this.manager.open_file(Path::new(&p), None, this.config.editor.soft_breaks, now_ms()).is_ok() {
                        this.sync_source_editor_from_tab(w, cx);
                        cx.notify();
                    }
                })),
        );
    }
    list
}
