//! 左侧可拖拽多根目录文件树（含实时筛选、隐藏文件开关、Lucide 图标与右键菜单）及书签面板。

use crate::actions::{FileNew, FileOpenWorkspace};
use crate::state::{DividerKind, EditorPopup, MarkPureWindow, ModalKind, now_ms};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::ui_chrome::{mini_icon_btn, panel_header_row, svg_icon, v_resize_handle};
use crate::workspace_transitions::{WorkspaceIntent, apply as apply_workspace_intent};
use fs::{FileEntry, GitStatus};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled, Window,
    component::{Sizable as _, button::{Button, ButtonVariants as _}, h_flex, input::Input, v_flex},
    div, px,
};
use gpui_kit::TestSupportExt as _;

use mt_core::theme::RgbaColor;
use std::path::PathBuf;

pub fn render_left_sidebar(
    win: &MarkPureWindow,
    _window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let roots = win.config.workspace_roots().to_vec();
    let active_root_id = win.config.active_workspace_root_id.clone();
    let bookmarks = win.hub.list_bookmarks();
    let filter_q = win.file_filter_input.read(cx).value().to_string().to_ascii_lowercase();
    let hover_row = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let cur_path = win
        .manager
        .active_tab()
        .and_then(|tab| tab.document.path())
        .map(|p| p.to_string_lossy().to_string());

    // 多根目录切换胶囊条
    let mut root_pills = h_flex().gap_1().flex_wrap().px_2().py_1();
    for r in &roots {
        let is_act = active_root_id.as_deref() == Some(&r.id);
        let rid_act = r.id.clone();
        let rid_del = r.id.clone();
        let pill_bg = if is_act {
            mix_rgba(t.accent, t.bg_secondary, 0.18)
        } else {
            t.bg
        };
        let pill_border = if is_act { t.accent.with_alpha(0.6) } else { t.border };
        let pill_fg = if is_act { t.accent } else { t.text_secondary };
        root_pills = root_pills.child(
            h_flex()
                .id(SharedString::from(format!("root-pill-{}", r.id)))
                .px_2()
                .py_0p5()
                .gap_1()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(rgba_to_hsla(pill_border))
                .bg(rgba_to_hsla(pill_bg))
                .text_color(rgba_to_hsla(pill_fg))
                .text_xs()
                .cursor_pointer()
                .child(svg_icon("folder", 12.0, rgba_to_hsla(pill_fg)))
                .child(div().max_w(px(140.0)).truncate().child(r.name.clone()))
                .child(
                    div()
                        .id(SharedString::from(format!("root-del-{}", r.id)))
                        .p_0p5()
                        .rounded_full()
                        .hover(move |s| s.bg(hover_row))
                        .child(svg_icon("x", 10.5, rgba_to_hsla(t.text_secondary)))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            apply_workspace_intent(this, WorkspaceIntent::RemoveRoot { id: rid_del.clone() }, Some(w), cx);
                        })),
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    apply_workspace_intent(this, WorkspaceIntent::ActivateRoot { id: rid_act.clone() }, Some(w), cx);
                })),
        );
    }

    let mut tree_list = v_flex()
        .id("sidebar-tree-scroll").test_support()
        .flex_1()
        .overflow_y_scroll()
        .px_1()
        .py_1()
        .gap_0p5();
    if roots.is_empty() {
        tree_list = tree_list.child(
            v_flex()
                .gap_2p5()
                .p_3()
                .items_center()
                .child(svg_icon("folder-open", 24.0, rgba_to_hsla(t.text_secondary.with_alpha(0.6))))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgba_to_hsla(t.text_secondary))
                        .child(win.tr("sidebar.no_folder", "No folder opened").to_string()),
                )
                .child(
                    Button::new("sb-open-ws")
                        .secondary()
                        .label(win.tr("workspace.open_folder", "Open Folder").to_string())
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(FileOpenWorkspace), cx)),
                ),
        );
    } else if let Some(act_id) = active_root_id.as_deref().or_else(|| roots.first().map(|r| r.id.as_str()))
        && let Some(entries) = win.hub.trees.get(act_id)
    {
        for e in entries {
            if entry_matches_filter(e, &filter_q) {
                tree_list = tree_list.child(render_entry(win, e, 0, act_id, &filter_q, cx));
            }
        }
    }

    let mut bm_list = v_flex().gap_0p5().px_1p5().pb_2();
    if bookmarks.is_empty() {
        bm_list = bm_list.child(
            div()
                .px_1p5()
                .py_1()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary.with_alpha(0.75)))
                .child(win.tr("bookmarks.no_bookmarks", "No bookmarks").to_string()),
        );
    } else {
        for b in bookmarks.iter().take(12) {
            let bp = b.path.clone();
            let bid = b.id.clone();
            bm_list = bm_list.child(
                h_flex()
                    .id(SharedString::from(format!("bm-row-{}", b.id)))
                    .justify_between()
                    .items_center()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_row))
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .overflow_hidden()
                            .child(svg_icon("bookmark", 12.5, rgba_to_hsla(t.accent)))
                            .child(div().text_xs().truncate().child(b.title.clone())),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("bm-del-{}", b.id)))
                            .p_0p5()
                            .rounded_sm()
                            .hover(move |s| s.bg(hover_row))
                            .child(svg_icon("x", 11.0, rgba_to_hsla(t.text_secondary)))
                            .on_click(cx.listener(move |this, _, _w, cx| {
                                let _ = this.hub.remove_bookmark(&bid);
                                cx.notify();
                            })),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let _ = this.manager.open_file(
                            std::path::Path::new(&bp),
                            None,
                            this.config.editor.soft_breaks,
                            now_ms(),
                        );
                        this.sync_source_editor_from_tab(w, cx);
                        this.refresh_spellcheck();
                        cx.notify();
                    })),
            );
        }
    }

    let hidden_tip = if win.show_hidden_files {
        win.tr("workspace.toggle_hidden_hide", "Hide hidden files")
    } else {
        win.tr("workspace.toggle_hidden_show", "Show hidden files")
    };

    let sidebar = v_flex()
        .w(px(win.sidebar_width))
        .h_full()
        .bg(rgba_to_hsla(t.bg_secondary))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .px_2p5()
                .py_1p5()
                .border_b_1()
                .border_color(rgba_to_hsla(t.border))
                .child(panel_header_row(
                    win.tr("sidebar.explorer", "Explorer").to_string(),
                    "folder-open",
                    t,
                ))
                .child(
                    h_flex()
                        .gap_0p5()
                        .items_center()
                        .child(mini_icon_btn(
                            "sb-new-file",
                            "file-plus",
                            win.tr("workspace.new_file", "New File"),
                            false,
                            t,
                            cx.listener(|this, _, w, cx| {
                                if this.config.get_active_workspace_root().is_some() {
                                    let def_name = this.tr("workspace.new_file_default", "untitled.md").to_string();
                                    this.modal_query_input.update(cx, |s, cx| {
                                        s.set_value(def_name, w, cx);
                                        s.focus(w, cx);
                                    });
                                    this.active_modal = Some(ModalKind::NewFilePrompt);
                                    cx.notify();
                                } else {
                                    w.dispatch_action(Box::new(FileNew), cx);
                                }
                            }),
                        ))
                        .child(mini_icon_btn(
                            "sb-add-root",
                            "folder-plus",
                            win.tr("sidebar.add_root_tooltip", "Add workspace folder"),
                            false,
                            t,
                            |_, window, cx| window.dispatch_action(Box::new(FileOpenWorkspace), cx),
                        ))
                        .child(mini_icon_btn(
                            "sb-toggle-hidden",
                            if win.show_hidden_files { "eye" } else { "eye-off" },
                            hidden_tip,
                            win.show_hidden_files,
                            t,
                            cx.listener(|this, _, _w, cx| {
                                this.show_hidden_files = !this.show_hidden_files;
                                this.hub.sync_roots(this.config.workspace_roots(), 6, this.show_hidden_files);
                                cx.notify();
                            }),
                        )),
                ),
        )
        .child(div().px_2().pt_1p5().pb_1().child(Input::new(&win.file_filter_input).small()))
        .child(root_pills)
        .child(tree_list)
        .child(
            v_flex()
                .border_t_1()
                .border_color(rgba_to_hsla(t.border))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .px_2p5()
                        .py_1()
                        .child(panel_header_row(
                            win.tr("sidebar.bookmarks", "Bookmarks").to_string(),
                            "bookmark",
                            t,
                        ))
                        .child(mini_icon_btn(
                            "sb-bm-add",
                            "bookmark-plus",
                            win.tr("sidebar.add_bookmark_tooltip", "Bookmark current file"),
                            false,
                            t,
                            cx.listener(move |this, _, _w, cx| {
                                if let Some(p) = &cur_path {
                                    let name = std::path::Path::new(p)
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("Note");
                                    let _ = this.hub.add_bookmark(
                                        p,
                                        name,
                                        this.config.active_workspace_root_id.as_deref(),
                                    );
                                    cx.notify();
                                }
                            }),
                        )),
                )
                .child(bm_list),
        );

    h_flex()
        .h_full()
        .child(sidebar)
        .child(v_resize_handle(
            "left-sidebar-resize",
            win.dragging_divider == Some(DividerKind::LeftSidebar),
            t,
            cx.listener(|this, _: &MouseDownEvent, _w, cx| {
                this.dragging_divider = Some(DividerKind::LeftSidebar);
                cx.notify();
            }),
        ))
}

fn entry_matches_filter(entry: &FileEntry, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    if entry.name.to_ascii_lowercase().contains(q) {
        return true;
    }
    entry.children.iter().any(|c| entry_matches_filter(c, q))
}

fn render_entry(
    win: &MarkPureWindow,
    entry: &FileEntry,
    depth: usize,
    root_id: &str,
    filter_q: &str,
    cx: &mut Context<MarkPureWindow>,
) -> gpui_kit::AnyElement {
    let t = &win.cached_resolved_theme;
    let is_expanded = !filter_q.is_empty()
        || win.config.get_expanded_dirs_for(root_id).contains(&entry.path);
    let active_path = win
        .manager
        .active_tab()
        .and_then(|tab| tab.document.path())
        .map(|p| p.to_string_lossy().to_string());
    let is_current = active_path.as_deref() == Some(entry.path.as_str());
    let indent = 8.0 + (depth as f32) * 14.0;
    let path_click = entry.path.clone();
    let path_ctx = entry.path.clone();
    let rid_click = root_id.to_string();
    let rid_ctx = root_id.to_string();
    let is_dir = entry.is_dir;

    let git_badge = match entry.git_status {
        Some(GitStatus::Modified) => ("M", Some(RgbaColor::rgb(0xdc, 0xdc, 0xaa))),
        Some(GitStatus::Added) => ("A", Some(RgbaColor::rgb(0x4e, 0xc9, 0xb0))),
        Some(GitStatus::Untracked) => ("U", Some(RgbaColor::rgb(0x56, 0x9c, 0xd6))),
        Some(GitStatus::Deleted) => ("D", Some(RgbaColor::rgb(0xf1, 0x4c, 0x4c))),
        _ => ("", None),
    };

    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let active_bg = rgba_to_hsla(mix_rgba(t.accent, t.bg_secondary, 0.16));
    let icon_col = rgba_to_hsla(if is_current { t.accent } else { t.text_secondary });

    let mut left_part = h_flex().gap_1().items_center().overflow_hidden();
    if is_dir {
        left_part = left_part
            .child(svg_icon(
                if is_expanded { "chevron-down" } else { "chevron-right" },
                12.0,
                rgba_to_hsla(t.text_secondary),
            ))
            .child(svg_icon(
                if is_expanded { "folder-open" } else { "folder" },
                13.5,
                icon_col,
            ));
    } else {
        left_part = left_part
            .child(div().w(px(12.0)))
            .child(svg_icon("file-text", 13.5, icon_col));
    }
    left_part = left_part.child(
        div()
            .text_xs()
            .truncate()
            .text_color(rgba_to_hsla(if is_current { t.accent } else { t.text }))
            .child(entry.name.clone()),
    );

    let mut row = h_flex()
        .id(SharedString::from(format!("tree-{}", entry.path)))
        .justify_between()
        .items_center()
        .pl(px(indent))
        .pr_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .bg(if is_current { active_bg } else { gpui_kit::transparent_black() })
        .hover(move |s| if is_current { s } else { s.bg(hover_bg) })
        .child(left_part)
        .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
            this.popup_menu = Some(EditorPopup::FileContextMenu {
                path: path_ctx.clone(),
                is_dir,
                root_id: rid_ctx.clone(),
                pos: ev.position,
            });
            cx.notify();
        }));

    if let Some(gc) = git_badge.1 {
        row = row.child(div().text_xs().text_color(rgba_to_hsla(gc)).child(git_badge.0));
    }

    if is_dir {
        let mut container = v_flex().child(row.on_click(cx.listener(move |this, _, w, cx| {
            apply_workspace_intent(
                this,
                WorkspaceIntent::ToggleExpanded { root_id: rid_click.clone(), path: path_click.clone() },
                Some(w),
                cx,
            );
        })));
        if is_expanded {
            for child in &entry.children {
                if entry_matches_filter(child, filter_q) {
                    container = container.child(render_entry(win, child, depth + 1, root_id, filter_q, cx));
                }
            }
        }
        container.into_any_element()
    } else {
        row.on_click(cx.listener(move |this, _, w, cx| {
            let pb = PathBuf::from(&path_click);
            if this
                .manager
                .open_file(&pb, Some(rid_click.clone()), this.config.editor.soft_breaks, now_ms())
                .is_ok()
            {
                apply_workspace_intent(this, WorkspaceIntent::RecentFile { path: path_click.clone() }, Some(w), cx);
            }
        }))
        .into_any_element()
    }
}
