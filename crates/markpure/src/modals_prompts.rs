//! 带一个输入框的提示弹窗：插入链接 / 图片、新建文件、新建文件夹、重命名。
//!
//! 「确定」按钮和输入框里的回车走同一个确认入口（[`MarkPureWindow::confirm_active_prompt`]）。
//! 回归：提示弹窗里按回车没有反应，只能去点「确定」。

use crate::state::{MarkPureWindow, ModalKind, now_ms};
use crate::toolbar::edit_selection;
use crate::ui_chrome::observed;
use crate::workspace_transitions::{WorkspaceIntent, apply as apply_workspace_intent};
use gpui_kit::{
    Context, IntoElement, ParentElement as _, Styled, Window,
    component::{button::{Button, ButtonVariants as _}, h_flex, input::Input, v_flex},
    div,
};
use mp_editor::links::insert_link;
use std::path::Path;

/// 提示类弹窗：回车即「确定」。命令面板、快速切换在各自的选择器按键里处理回车。
pub(crate) fn is_prompt(modal: &ModalKind) -> bool {
    matches!(
        modal,
        ModalKind::LinkPrompt
            | ModalKind::ImagePrompt
            | ModalKind::NewFilePrompt
            | ModalKind::NewFolderPrompt(_)
            | ModalKind::RenameFilePrompt(_)
    )
}

impl MarkPureWindow {
    /// 确认当前打开的提示弹窗。「确定」按钮与输入框里的回车都走这里；不是提示类
    /// 弹窗时什么都不做。
    pub fn confirm_active_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.active_modal.clone().filter(is_prompt) else { return };
        let answer = self.modal_query_input.read(cx).value().to_string();
        self.active_modal = None;
        match modal {
            ModalKind::LinkPrompt => edit_selection(self, window, cx, |tab| {
                insert_link(tab, &answer, false, now_ms());
            }),
            ModalKind::ImagePrompt => edit_selection(self, window, cx, |tab| {
                insert_link(tab, &answer, true, now_ms());
            }),
            ModalKind::NewFilePrompt => create_file_in_workspace(self, &answer, window, cx),
            ModalKind::NewFolderPrompt(parent) => create_folder(self, &parent, &answer, window, cx),
            ModalKind::RenameFilePrompt(old) => rename_path(self, &old, &answer, window, cx),
            _ => {}
        }
        cx.notify();
    }
}

fn create_file_in_workspace(
    this: &mut MarkPureWindow,
    name: &str,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    if fs::validate_file_name(name).is_ok()
        && let Some(root) = this.config.get_active_workspace_root().cloned()
    {
        let target = Path::new(&root.path).join(name);
        if std::fs::OpenOptions::new().create_new(true).write(true).open(&target).is_ok() {
            apply_workspace_intent(
                this,
                WorkspaceIntent::FileCreated { path: target.to_string_lossy().to_string(), root_id: root.id.clone() },
                Some(window),
                cx,
            );
        }
    }
}

fn create_folder(
    this: &mut MarkPureWindow,
    parent: &str,
    name: &str,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    if fs::validate_file_name(name).is_ok() {
        let target = Path::new(parent).join(name);
        if std::fs::create_dir_all(&target).is_ok() {
            apply_workspace_intent(
                this,
                WorkspaceIntent::FolderCreated { path: target.to_string_lossy().to_string() },
                Some(window),
                cx,
            );
        }
    }
}

fn rename_path(
    this: &mut MarkPureWindow,
    old: &str,
    name: &str,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    if fs::validate_file_name(name).is_ok()
        && let Some(parent) = Path::new(old).parent()
    {
        let target = parent.join(name);
        if std::fs::rename(old, &target).is_ok() {
            apply_workspace_intent(
                this,
                WorkspaceIntent::Renamed { old: old.to_string(), new: target.to_string_lossy().to_string() },
                Some(window),
                cx,
            );
        }
    }
}

/// 插入链接 / 图片：标题、「地址」输入框与两个按钮。`image` 决定标题和按钮 id 的前缀。
pub(crate) fn render_url_prompt(
    win: &MarkPureWindow,
    image: bool,
    cx: &mut Context<MarkPureWindow>,
) -> impl IntoElement {
    let (title, id) = if image {
        (win.tr("toolbar.insert_image", "Insert Image"), "ip")
    } else {
        (win.tr("dialog.insert_link", "Insert Link"), "lp")
    };
    prompt(win, cx, title, id, win.tr("dialog.insert", "Insert"))
}

pub(crate) fn render_new_file_prompt(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    prompt(win, cx, win.tr("workspace.new_file", "New File"), "nf", win.tr("dialog.create", "Create"))
}

pub(crate) fn render_new_folder_prompt(win: &MarkPureWindow, _parent: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    prompt(win, cx, win.tr("workspace.new_folder", "New Folder"), "nd", win.tr("dialog.create", "Create"))
}

pub(crate) fn render_rename_prompt(win: &MarkPureWindow, _old_path: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    prompt(win, cx, win.tr("workspace.rename", "Rename"), "rn", win.tr("action.confirm", "Confirm"))
}

/// 提示弹窗的骨架：标题、输入框、「取消」「确定」（两个按钮都带端到端定位 id）。
fn prompt(
    win: &MarkPureWindow,
    cx: &mut Context<MarkPureWindow>,
    title: &str,
    id: &'static str,
    ok_label: &str,
) -> impl IntoElement {
    v_flex()
        .gap_3()
        .child(div().text_sm().child(title.to_string()))
        .child(Input::new(&win.modal_query_input))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(observed(
                    format!("{id}-cancel-hit"),
                    Button::new(format!("{id}-cancel"))
                        .secondary()
                        .label(win.tr("action.cancel", "Cancel").to_string())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_modal = None;
                            cx.notify();
                        })),
                ))
                .child(observed(
                    format!("{id}-ok-hit"),
                    Button::new(format!("{id}-ok"))
                        .primary()
                        .label(ok_label.to_string())
                        .on_click(cx.listener(|this, _, w, cx| this.confirm_active_prompt(w, cx))),
                )),
        )
}
