//! 关闭标签页前的「未保存」确认与「文件被外部修改」冲突提示。

use crate::commands_exec::save_active_tab;
use crate::state::{MarkPureWindow, now_ms};
use crate::theme_bridge::rgba_to_hsla;
use crate::ui_chrome::observed;
use gpui_kit::{
    Context, IntoElement, ParentElement as _, Styled,
    component::{button::{Button, ButtonVariants as _}, h_flex, v_flex},
    div,
};

pub(crate) fn render_unsaved_dialog(win: &MarkPureWindow, tid: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let tab_name = win
        .manager
        .tabs
        .iter()
        .find(|t| t.id == tid)
        .map(|t| t.document.file_name().to_string())
        .unwrap_or_else(|| win.tr("tab.untitled", "Untitled").to_string());
    let msg = win.tr_fmt("dialog.unsaved_message", "\"{name}\" has unsaved changes. Save before closing?", &[("name", &tab_name)]);
    let (id_disc, id_save) = (tid.to_string(), tid.to_string());
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("dialog.unsaved_title", "Save changes before closing?").to_string()))
        .child(div().text_xs().text_color(rgba_to_hsla(win.cached_resolved_theme.text_secondary)).child(msg))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(observed("uc-cancel-hit", Button::new("uc-cancel").secondary().label(win.tr("action.cancel", "Cancel").to_string()).on_click(cx.listener(|this, _, _w, cx| {
                    this.active_modal = None;
                    cx.notify();
                }))))
                .child(observed("uc-disc-hit", Button::new("uc-disc").danger().label(win.tr("dialog.discard", "Don't Save").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    this.active_modal = None;
                    this.manager.close_tab(&id_disc);
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                }))))
                .child(observed("uc-save-hit", Button::new("uc-save").primary().label(win.tr("dialog.save_and_close", "Save & Close").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    this.active_modal = None;
                    save_active_tab(this, false, now_ms());
                    this.manager.close_tab(&id_save);
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                })))),
        )
}

pub(crate) fn render_conflict_dialog(win: &MarkPureWindow, tid: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let id_reload = tid.to_string();
    let tab_name = win
        .manager
        .tabs
        .iter()
        .find(|t| t.id == tid)
        .map(|t| t.document.file_name().to_string())
        .unwrap_or_default();
    let msg = win.tr_fmt("dialog.file_changed_message", "{name} was modified externally. Reload?", &[("name", &tab_name)]);
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("dialog.file_changed_title", "File Modified Externally").to_string()))
        .child(div().text_xs().text_color(rgba_to_hsla(win.cached_resolved_theme.text_secondary)).child(msg))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("cf-keep").secondary().label(win.tr("dialog.keep_mine", "Keep Mine").to_string()).on_click(cx.listener(|this, _, _w, cx| { this.active_modal = None; cx.notify(); })))
                .child(Button::new("cf-reload").primary().label(win.tr("dialog.reload", "Reload").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    this.active_modal = None;
                    if let Some(t) = this.manager.tabs.iter_mut().find(|t| t.id == id_reload) {
                        let _ = t.reload_from_disk(now_ms());
                    }
                    this.sync_source_editor_from_tab(w, cx);
                    cx.notify();
                }))),
        )
}
