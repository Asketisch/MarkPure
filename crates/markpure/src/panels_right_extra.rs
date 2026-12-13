//! 右侧检视面板下半部分：GPU 分支撤销树可视化与工作区全文搜索/两步预览替换。

use crate::actions::{UndoTreeGoToParent, UndoTreePruneCurrent};
use crate::state::MarkPureWindow;
use crate::theme_bridge::{contrast_fg, mix_rgba, rgba_to_hsla};
use crate::ui_chrome::observed;
use crate::workspace_transitions::{WorkspaceIntent, apply as apply_workspace_intent};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    PathBuilder, SharedString, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window, canvas,
    component::{button::{Button, ButtonVariants as _}, h_flex, input::Input, v_flex},
    div, fill, point, px,
};
use mt_core::theme::RgbaColor;
use search::SearchOptions;
use std::collections::HashMap;
use std::path::Path;

pub fn render_undo_tree_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let Some(tab) = win.manager.active_tab() else {
        return v_flex()
            .p_3()
            .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("undoTree.no_active_tab", "No active tab").to_string()))
            .into_any_element();
    };
    let summaries = tab.undo_tree.summaries();
    let mut parent_children: HashMap<String, Vec<String>> = HashMap::new();
    for s in &summaries {
        if let Some(pid) = &s.parent_id {
            parent_children.entry(pid.clone()).or_default().push(s.id.clone());
        }
    }
    let mut coords: Vec<(String, f32, f32, String, bool)> = Vec::new();
    let cur_id = tab.undo_tree.current_id.clone();
    let root_id = tab.undo_tree.root_id.clone();
    layout_undo_coords(&root_id, 0, &mut 0usize, &summaries, &parent_children, &mut coords);

    let dag_h = (coords.len().max(1) as f32) * 28.0 + 20.0;
    let coords_paint = coords.clone();
    let edges_paint: Vec<(String, String)> = summaries
        .iter()
        .filter_map(|s| s.parent_id.as_ref().map(|p| (p.clone(), s.id.clone())))
        .collect();
    let accent_col = t.accent;
    let border_col = t.border;
    let cur_id_paint = cur_id.clone();

    let graph = canvas(
        move |_b, _w, _cx| {},
        move |bounds, _, window, _cx| {
            let pos_map: HashMap<&str, (f32, f32)> =
                coords_paint.iter().map(|(id, x, y, _, _)| (id.as_str(), (*x, *y))).collect();
            let ox = crate::wysiwyg_canvas::pf(bounds.origin.x);
            let oy = crate::wysiwyg_canvas::pf(bounds.origin.y);
            for (p, c) in &edges_paint {
                if let (Some(&(p_x, p_y)), Some(&(cx_pt, cy_pt))) = (pos_map.get(p.as_str()), pos_map.get(c.as_str())) {
                    let mut pb = PathBuilder::stroke(px(1.5));
                    pb.move_to(point(px(ox + p_x + 5.0), px(oy + p_y + 5.0)));
                    pb.line_to(point(px(ox + cx_pt + 5.0), px(oy + cy_pt + 5.0)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, rgba_to_hsla(border_col));
                    }
                }
            }
            for (id, x, y, _, _) in &coords_paint {
                let active = *id == cur_id_paint;
                let col = if active { accent_col } else { border_col };
                window.paint_quad(fill(
                    gpui_kit::Bounds::new(
                        point(px(ox + *x), px(oy + *y)),
                        gpui_kit::size(px(10.0), px(10.0)),
                    ),
                    rgba_to_hsla(col),
                ));
            }
        },
    )
    .w_full()
    .h(px(dag_h));

    let mut nodes_list = v_flex().gap_1();
    for (id, _, _, lbl, is_path) in coords {
        let nid = id.clone();
        let active = id == cur_id;
        let row_bg = if active {
            mix_rgba(t.accent, t.bg_secondary, 0.22)
        } else if is_path {
            t.bg
        } else {
            t.bg_secondary
        };
        nodes_list = nodes_list.child(
            div()
                .id(SharedString::from(format!("undo-node-{id}")))
                .test_support()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .bg(rgba_to_hsla(row_bg))
                .text_color(rgba_to_hsla(if active { t.accent } else { t.text }))
                .text_xs()
                .child(format!("{} {id} · {lbl}", if active { "▸" } else { "·" }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, w, cx| {
                    if let Some(tab) = this.manager.active_tab_mut() {
                        tab.switch_undo_node(&nid);
                    }
                    this.sync_source_editor_from_tab(w, cx);
                    cx.notify();
                })),
        );
    }

    v_flex()
        .p_2()
        .gap_2()
        .child(
            h_flex()
                .gap_1p5()
                .child(
                    Button::new("undo-parent")
                        .secondary()
                        .label(win.tr("undoTree.parent", "Parent").to_string())
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(UndoTreeGoToParent), cx)),
                )
                .child(
                    Button::new("undo-prune")
                        .secondary()
                        .label(win.tr("undoTree.prune", "Prune").to_string())
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(UndoTreePruneCurrent), cx)),
                ),
        )
        .child(graph)
        .child(nodes_list)
        .into_any_element()
}

fn layout_undo_coords(
    node_id: &str,
    col: usize,
    row_counter: &mut usize,
    summaries: &[mt_core::undo_tree::UndoNodeSummary],
    children_map: &HashMap<String, Vec<String>>,
    out: &mut Vec<(String, f32, f32, String, bool)>,
) {
    if let Some(s) = summaries.iter().find(|n| n.id == node_id) {
        let r = *row_counter;
        *row_counter += 1;
        out.push((
            s.id.clone(),
            14.0 + (col as f32) * 16.0,
            10.0 + (r as f32) * 26.0,
            s.label.clone(),
            s.is_current,
        ));
        if let Some(kids) = children_map.get(node_id) {
            for (ci, k) in kids.iter().enumerate() {
                layout_undo_coords(k, col + ci, row_counter, summaries, children_map, out);
            }
        }
    }
}

pub fn render_search_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let root_chip_lbl = if win.ws_search_all_roots {
        win.tr("search.all_roots", "All Roots")
    } else {
        win.tr("search.active_root", "Active Root")
    };
    let mut root = v_flex()
        .p_2()
        .gap_2()
        // 两个输入框各包一层带 id 的容器：端到端驱动器按它点进去、在其中打字。
        .child(div().id("ws-query-field").test_support().child(Input::new(&win.ws_search_input)))
        .child(div().id("ws-replace-field").test_support().child(Input::new(&win.ws_replace_input)))
        .child(
            h_flex()
                .gap_1()
                .flex_wrap()
                .child(toggle_chip("Aa", win.ws_case, "ws-case", cx.listener(|this, _, _w, cx| { this.ws_case = !this.ws_case; cx.notify(); }), t))
                .child(toggle_chip(".*", win.ws_regex, "ws-re", cx.listener(|this, _, _w, cx| { this.ws_regex = !this.ws_regex; cx.notify(); }), t))
                .child(toggle_chip("Ab", win.ws_whole, "ws-word", cx.listener(|this, _, _w, cx| { this.ws_whole = !this.ws_whole; cx.notify(); }), t))
                .child(toggle_chip(root_chip_lbl, win.ws_search_all_roots, "ws-all", cx.listener(|this, _, _w, cx| { this.ws_search_all_roots = !this.ws_search_all_roots; cx.notify(); }), t)),
        )
        .child(
            h_flex()
                .gap_1()
                .child(observed("ws-find-btn-hit", Button::new("ws-find-btn").secondary().label(win.tr("action.search", "Search").to_string()).on_click(cx.listener(|this, _, _w, cx| {
                    let q = this.ws_search_input.read(cx).value().to_string();
                    let opts = SearchOptions { case_sensitive: this.ws_case, whole_word: this.ws_whole, use_regex: this.ws_regex, max_depth: Some(10) };
                    match this.hub.search_roots(&this.config, this.ws_search_all_roots, &q, &opts) {
                        Ok(res) => { this.ws_search_results = Some(res); this.ws_replace_previews.clear(); }
                        Err(e) => this.status_message = Some(e),
                    }
                    cx.notify();
                }))))
                .child(observed("ws-prev-btn-hit", Button::new("ws-prev-btn").secondary().label(win.tr("search.preview", "Preview").to_string()).on_click(cx.listener(|this, _, _w, cx| {
                    let q = this.ws_search_input.read(cx).value().to_string();
                    let r = this.ws_replace_input.read(cx).value().to_string();
                    let opts = SearchOptions { case_sensitive: this.ws_case, whole_word: this.ws_whole, use_regex: this.ws_regex, max_depth: Some(10) };
                    match this.hub.preview_workspace_replace(&this.config, this.ws_search_all_roots, &q, &r, &opts) {
                        Ok(p) => this.ws_replace_previews = p,
                        Err(e) => this.status_message = Some(e),
                    }
                    cx.notify();
                }))))
                .child(observed("ws-repl-btn-hit", Button::new("ws-repl-btn").primary().label(win.tr("action.replace", "Replace").to_string()).on_click(cx.listener(|this, _, w, cx| {
                    let q = this.ws_search_input.read(cx).value().to_string();
                    let r = this.ws_replace_input.read(cx).value().to_string();
                    let opts = SearchOptions { case_sensitive: this.ws_case, whole_word: this.ws_whole, use_regex: this.ws_regex, max_depth: Some(10) };
                    match this.hub.execute_workspace_replace(&this.config, this.ws_search_all_roots, &q, &r, &opts) {
                        Ok(s) => {
                            this.ws_replace_previews.clear();
                            let summary = this.tr_fmt(
                                "search.replace_done",
                                "Replaced {n} in {f} files",
                                &[("n", &s.total_replacements.to_string()), ("f", &s.total_files_modified.to_string())],
                            );
                            // 已经打开的文件被改了：干净的标签页立刻重载（不等文件监视），有
                            // 未保存修改的标记冲突。回归：替换后标签页里还是旧内容，再保存
                            // 一次就把刚替换的结果盖掉。
                            let roots = this.config.workspace_roots().to_vec();
                            let mut files: Vec<String> = s.results.iter().map(|r| r.file_path.clone()).collect();
                            files.dedup();
                            for file in files {
                                let root_id = roots.iter().find(|root| file.starts_with(&root.path)).map(|root| root.id.clone());
                                if let Some(workspace_id) = root_id {
                                    apply_workspace_intent(
                                        this,
                                        WorkspaceIntent::ExternalChange { workspace_id, path: file },
                                        Some(w),
                                        cx,
                                    );
                                }
                            }
                            // 重载会顺手写一条「Reloaded」状态：替换结果要说在最后。
                            this.status_message = Some(summary);
                        }
                        Err(e) => this.status_message = Some(e),
                    }
                    cx.notify();
                })))),
        );

    if !win.ws_replace_previews.is_empty() {
        for (i, pv) in win.ws_replace_previews.iter().take(40).enumerate() {
            let fnm = Path::new(&pv.file_path).file_name().and_then(|s| s.to_str()).unwrap_or(&pv.file_path);
            root = root.child(
                v_flex()
                    .id(SharedString::from(format!("ws-pv-{i}")))
                    .test_support()
                    .p_1p5()
                    .rounded_md()
                    .bg(rgba_to_hsla(t.bg))
                    .border_1()
                    .border_color(rgba_to_hsla(t.border))
                    .child(div().text_xs().text_color(rgba_to_hsla(t.accent)).child(format!("{fnm}:{}", pv.line_number)))
                    .child(div().text_xs().text_color(rgba_to_hsla(t.error_color)).child(format!("- {}", pv.line_before)))
                    .child(div().text_xs().text_color(rgba_to_hsla(RgbaColor::rgb(0x2e, 0xa0, 0x43))).child(format!("+ {}", pv.line_after))),
            );
        }
    } else if let Some(res) = &win.ws_search_results {
        let summary = win.tr_fmt(
            "search.matches_in_files",
            "{m} matches in {f} files",
            &[("m", &res.total_matches.to_string()), ("f", &res.total_files.to_string())],
        );
        root = root.child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(summary));
        for (i, m) in res.matches.iter().take(60).enumerate() {
            let p = m.file.clone();
            let line = m.line_number as usize;
            // 匹配在行内的字节偏移与长度：点结果时把匹配的文字选中。
            let (column, match_len) = (m.column, m.match_length);
            let fnm = Path::new(&p).file_name().and_then(|s| s.to_str()).unwrap_or(&p).to_string();
            root = root.child(
                v_flex()
                    .id(SharedString::from(format!("ws-m-{i}")))
                    .test_support()
                    .p_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(div().text_xs().text_color(rgba_to_hsla(t.accent)).child(format!("{fnm}:{line}")))
                    .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).truncate().child(m.content.trim().to_string()))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        // 与快速切换器同一个打开入口（最近文件、拼写检查、会话都跟上），
                        // 并把匹配的文字选中——不只是把光标放到那一行开头；视口在下一帧
                        // 排版后跟着光标走。
                        crate::commands_exec::open_path_in_manager(this, Path::new(&p), w, cx);
                        if let Some(tab) = this.manager.active_tab_mut() {
                            let bytes = tab.document.len_bytes();
                            let line_start = tab.document.line_to_byte(line.saturating_sub(1));
                            let at = |offset: usize| tab.document.byte_to_char((line_start + offset).min(bytes));
                            let (from, to) = (at(column), at(column + match_len));
                            tab.selection = mt_core::selection::Selection {
                                ranges: vec![mt_core::selection::SelectionRange::new(from, to)],
                                primary_index: 0,
                            };
                        }
                        this.sync_source_editor_from_tab(w, cx);
                        this.caret_seen = None;
                        cx.notify();
                    })),
            );
        }
    }
    root
}

fn toggle_chip(
    lbl: &str,
    active: bool,
    id: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
    t: &mt_core::theme::ResolvedTheme,
) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .border_1()
        .border_color(rgba_to_hsla(if active { t.accent } else { t.border }))
        .bg(rgba_to_hsla(if active { t.accent } else { t.bg }))
        .text_color(rgba_to_hsla(if active { contrast_fg(t.accent) } else { t.text_secondary }))
        .text_xs()
        .cursor_pointer()
        .child(lbl.to_string())
        .on_click(on_click)
}
