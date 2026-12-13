//! 窗口级上下文菜单：标签右键菜单与文件树右键菜单。

use crate::commands_exec::tear_off_tab_into_new_window;
use crate::state::{EditorPopup, MarkPureWindow, ModalKind};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::toolbar::close_tab_checked;
use crate::workspace_transitions::{WorkspaceIntent, apply as apply_workspace_intent};
use gpui_kit::{
    ClipboardItem, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled, Window,
    component::v_flex,
    div, px,
};
use gpui_kit::TestSupportExt as _;

use std::path::Path;

pub fn ctx_item(
    id: &'static str,
    label: &str,
    danger: bool,
    t: &mt_core::theme::ResolvedTheme,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.08));
    div()
        .id(id)
        .test_support()
        .px_2p5()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_xs()
        .text_color(rgba_to_hsla(if danger { t.error_color } else { t.text }))
        .hover(move |s| s.bg(hover_bg))
        .child(label.to_string())
        .on_click(on_click)
}

pub fn render_global_context_menu(
    win: &MarkPureWindow,
    cx: &mut Context<MarkPureWindow>,
) -> Option<gpui_kit::AnyElement> {
    let t = &win.cached_resolved_theme;
    let pop = win.popup_menu.as_ref()?;
    match pop {
        EditorPopup::TabContextMenu { tab_id, pos } => {
            let (tid1, tid2, tid3, tid4) = (tab_id.clone(), tab_id.clone(), tab_id.clone(), tab_id.clone());
            let menu = v_flex()
                .id("tab-ctx-pop").test_support()
                .absolute()
                .left(pos.x)
                .top(pos.y)
                .w(px(184.0))
                .p_1p5()
                .gap_0p5()
                .rounded_lg()
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .bg(rgba_to_hsla(t.bg))
                .child(ctx_item("tctx-cls", win.tr("tab.close", "Close Tab"), false, t, cx.listener(move |this, _, w, cx| {
                    this.popup_menu = None;
                    close_tab_checked(this, &tid1, w, cx);
                })))
                .child(ctx_item("tctx-oth", win.tr("tab.close_others", "Close Others"), false, t, cx.listener(move |this, _, w, cx| {
                    this.popup_menu = None;
                    this.manager.tabs.retain(|tb| tb.id == tid2 || tb.document.is_dirty());
                    this.manager.activate(&tid2);
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                })))
                .child(ctx_item("tctx-right", win.tr("tab.close_to_right", "Close to Right"), false, t, cx.listener(move |this, _, w, cx| {
                    this.popup_menu = None;
                    if let Some(idx) = this.manager.tabs.iter().position(|tb| tb.id == tid3) {
                        let keep: Vec<_> = this.manager.tabs.iter().enumerate().filter(|(i, tb)| *i <= idx || tb.document.is_dirty()).map(|(_, tb)| tb.id.clone()).collect();
                        this.manager.tabs.retain(|tb| keep.contains(&tb.id));
                    }
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                })))
                .child(ctx_item("tctx-all", win.tr("tab.close_all", "Close All"), false, t, cx.listener(|this, _, w, cx| {
                    this.popup_menu = None;
                    this.manager.tabs.retain(|tb| tb.document.is_dirty());
                    this.manager.active_tab_id = this.manager.tabs.first().map(|tb| tb.id.clone());
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                })))
                .child(div().h(px(1.0)).my_0p5().bg(rgba_to_hsla(t.border)))
                .child(ctx_item("tctx-pop", win.tr("tab.tear_off", "Open in New Window"), false, t, cx.listener(move |this, _, _, cx| {
                    this.popup_menu = None;
                    tear_off_tab_into_new_window(this, tid4.clone(), cx);
                })));
            Some(menu.into_any_element())
        }
        EditorPopup::FileContextMenu { path, is_dir, root_id: _, pos } => {
            let (p_rn, p_cp, p_rev, p_del) = (path.clone(), path.clone(), path.clone(), path.clone());
            let dir_parent = if *is_dir {
                path.clone()
            } else {
                Path::new(path).parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_else(|| path.clone())
            };
            let menu = v_flex()
                .id("file-ctx-pop").test_support()
                .absolute()
                .left(pos.x)
                .top(pos.y)
                .w(px(196.0))
                .p_1p5()
                .gap_0p5()
                .rounded_lg()
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .bg(rgba_to_hsla(t.bg))
                .child(ctx_item("fctx-nf", win.tr("workspace.new_file", "New File"), false, t, cx.listener(|this, _, w, cx| {
                    this.popup_menu = None;
                    let def = this.tr("workspace.new_file_default", "untitled.md").to_string();
                    this.modal_query_input.update(cx, |s, cx| { s.set_value(def, w, cx); s.focus(w, cx); });
                    this.active_modal = Some(ModalKind::NewFilePrompt);
                    cx.notify();
                })))
                .child(ctx_item("fctx-nd", win.tr("workspace.new_folder", "New Folder"), false, t, cx.listener(move |this, _, w, cx| {
                    this.popup_menu = None;
                    let def = this.tr("workspace.new_folder_default", "New Folder").to_string();
                    this.modal_query_input.update(cx, |s, cx| { s.set_value(def, w, cx); s.focus(w, cx); });
                    this.active_modal = Some(ModalKind::NewFolderPrompt(dir_parent.clone()));
                    cx.notify();
                })))
                .child(ctx_item("fctx-rn", win.tr("workspace.rename", "Rename"), false, t, cx.listener(move |this, _, w, cx| {
                    this.popup_menu = None;
                    let cur = Path::new(&p_rn).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    this.modal_query_input.update(cx, |s, cx| { s.set_value(cur, w, cx); s.focus(w, cx); });
                    this.active_modal = Some(ModalKind::RenameFilePrompt(p_rn.clone()));
                    cx.notify();
                })))
                .child(div().h(px(1.0)).my_0p5().bg(rgba_to_hsla(t.border)))
                .child(ctx_item("fctx-cp", win.tr("workspace.copy_absolute_path", "Copy Path"), false, t, cx.listener(move |this, _, _, cx| {
                    this.popup_menu = None;
                    cx.write_to_clipboard(ClipboardItem::new_string(p_cp.clone()));
                    cx.notify();
                })))
                .child(ctx_item("fctx-rev", win.tr("workspace.reveal_in_finder", "Reveal in Finder"), false, t, cx.listener(move |this, _, _, cx| {
                    this.popup_menu = None;
                    #[cfg(target_os = "macos")]
                    { let _ = std::process::Command::new("open").args(["-R", &p_rev]).spawn(); }
                    #[cfg(target_os = "windows")]
                    { let _ = std::process::Command::new("explorer").arg(&p_rev).spawn(); }
                    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
                    { let _ = std::process::Command::new("xdg-open").arg(Path::new(&p_rev).parent().unwrap_or(Path::new(&p_rev))).spawn(); }
                    cx.notify();
                })))
                .child(div().h(px(1.0)).my_0p5().bg(rgba_to_hsla(t.border)))
                .child(ctx_item("fctx-del", win.tr("workspace.delete", "Delete"), true, t, cx.listener(move |this, _, w, cx| {
                    this.popup_menu = None;
                    let path_ref = Path::new(&p_del);
                    let ok = if path_ref.is_dir() { std::fs::remove_dir_all(path_ref).is_ok() } else { std::fs::remove_file(path_ref).is_ok() };
                    if ok {
                        apply_workspace_intent(this, WorkspaceIntent::Deleted { path: p_del.clone() }, Some(w), cx);
                    }
                })));
            Some(menu.into_any_element())
        }
        _ => None,
    }
}
