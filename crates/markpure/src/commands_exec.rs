//! 命令效果应用端：无头解释器产出的状态与效果在这里落到 GPUI 窗口、
//! 文件系统对话框和剪贴板。文件读写、导出等辅助函数仍在本模块。

pub use crate::menu_actions_wiring::{wysiwyg_copy, wysiwyg_cut, wysiwyg_paste, wysiwyg_select_all};
use crate::actions::build_native_menus;
use crate::command_registry::{
    CommandState, DialogKind, Effect, ExportKind, FocusField, ImageChange, TabEdit, by_id, interpret,
};
use crate::state::{InspectorTab, MarkPureWindow, ModalKind, now_ms};
use crate::workspace_transitions::{WorkspaceIntent, apply as apply_workspace_intent};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, TaskExt as _, Window, WindowOptions, open_window,
};
use mt_core::config::AppConfig;
use mt_core::markdown_lint::LintReport;
use mp_editor::{
    AppCommand, BlockTemplate, MoveDir, ViewMode, clear_multi_cursor, copy_as_html, copy_as_markdown,
    copy_as_plain, demo_column_expand_down, insert_block_template, move_active_block,
    select_all_matches, select_next_match, select_same_word, toggle_inline_wrap,
    undo_last_cursor,
};
use rfd::FileDialog;
use std::path::Path;

pub fn handle_command_id(
    win: &mut MarkPureWindow,
    cmd_id: &str,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    let Some(cmd) = by_id(cmd_id) else { return; };
    execute_app_command(win, cmd, window, cx);
}

impl From<&MarkPureWindow> for CommandState {
    fn from(win: &MarkPureWindow) -> Self {
        Self {
            show_sidebar: win.show_sidebar,
            show_tab_bar: win.show_tab_bar,
            show_toolbar: win.show_toolbar,
            show_status_bar: win.show_status_bar,
            find_open: win.find_open,
            focus_mode: win.focus_mode,
            zen_mode: win.zen_mode,
            typewriter_mode: win.typewriter_mode,
            vim_mode: win.config.vim_mode,
            spellcheck_enabled: win.config.editor.spellcheck_enabled,
            ws_search_all_roots: win.ws_search_all_roots,
            inspector_tab: win.inspector_tab,
            settings_tab: win.settings_tab,
            view_mode: win.view_mode(),
            theme: win.config.theme,
            language: win.active_locale.clone(),
            status_message: win.status_message.clone(),
        }
    }
}

fn apply_state(win: &mut MarkPureWindow, s: &CommandState, cmd: AppCommand) {
    win.show_sidebar = s.show_sidebar;
    win.show_tab_bar = s.show_tab_bar;
    win.show_toolbar = s.show_toolbar;
    win.show_status_bar = s.show_status_bar;
    win.find_open = s.find_open;
    win.focus_mode = s.focus_mode;
    win.zen_mode = s.zen_mode;
    win.typewriter_mode = s.typewriter_mode;
    win.config.vim_mode = s.vim_mode;
    win.config.editor.spellcheck_enabled = s.spellcheck_enabled;
    win.ws_search_all_roots = s.ws_search_all_roots;
    win.inspector_tab = s.inspector_tab;
    win.settings_tab = s.settings_tab;
    win.config.theme = s.theme;
    win.status_message = s.status_message.clone();
    if cmd == AppCommand::ViewToggleVimMode {
        win.status_message = Some(
            if s.vim_mode {
                win.tr("status.vim_on", "Vim Mode ON")
            } else {
                win.tr("status.vim_off", "Vim Mode OFF")
            }
            .to_string(),
        );
    }
}

/// GPUI 适配：无头解释 + 效果应用。签名与旧版一致，调用方无需改动。
pub fn execute_app_command(
    win: &mut MarkPureWindow,
    cmd: AppCommand,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    // 源码区持有焦点时，文档的光标先跟上源码里的光标：命令作用在用户看得见的位置。
    win.sync_selection_from_source(window, cx);
    // 记下动手前的选区：命令如果改了文档，撤销时光标回到这里（格式化之后 ⌘Z，
    // 刚格式化的那段文字重新选中）。
    if let Some(tab) = win.manager.active_tab_mut() {
        tab.note_selection_before_edit();
    }
    let mut state = CommandState::from(&*win);
    let effects = interpret(cmd, &mut state);
    apply_state(win, &state, cmd);
    for effect in effects {
        apply_effect(win, effect, cmd, window, cx);
    }
    // 撤销、移动块等命令会挪动光标：下一帧排版后把光标带回视口。
    win.caret_seen = None;
    if win.find_open {
        win.refresh_find_matches(cx);
    }
    cx.notify();
}

fn apply_effect(
    win: &mut MarkPureWindow,
    effect: Effect,
    cmd: AppCommand,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    let ts = now_ms();
    match effect {
        Effect::Notify => cx.notify(),
        Effect::SaveConfig => win.mark_settings_saved(),
        Effect::SaveSession => win.save_session_tabs(),
        Effect::SyncSourceEditor => win.sync_source_editor_from_tab(window, cx),
        Effect::Focus(field) => match field {
            FocusField::Find => crate::editor_pane::focus_find_bar(win, window, cx),
            FocusField::WorkspaceSearch => {
                win.ws_search_input.update(cx, |s, cx| s.focus(window, cx));
            }
        },
        Effect::RefreshFindMatches => win.refresh_find_matches(cx),
        Effect::RefreshSpellcheck => win.refresh_spellcheck(),
        Effect::ToggleFullscreen => window.toggle_fullscreen(),
        Effect::ApplyTheme(tid) => {
            win.apply_theme_id(tid, cx);
        }
        Effect::SetLocale(code) => switch_lang(win, &code, window, cx),
        Effect::OpenUntitled => {
            win.manager.new_untitled(win.config.editor.soft_breaks, ts);
            win.sync_source_editor_from_tab(window, cx);
        }
        Effect::SaveTab { save_as } => save_active_tab(win, save_as, ts),
        Effect::CloseTab => {
            if let Some(tab) = win.manager.active_tab() {
                if tab.document.is_dirty() {
                    win.active_modal = Some(ModalKind::UnsavedClose(tab.id.clone()));
                } else {
                    let id = tab.id.clone();
                    win.manager.close_tab(&id);
                    win.sync_source_editor_from_tab(window, cx);
                    win.save_session_tabs();
                }
            }
        }
        Effect::OpenDialog(kind) => match kind {
            DialogKind::OpenFile => open_file_dialog(win, window, cx),
            DialogKind::OpenFolder => open_folder_dialog(win, window, cx),
        },
        Effect::Export(kind) => export_active(win, match kind {
            ExportKind::Html => ExportFmt::Html,
            ExportKind::Pdf => ExportFmt::Pdf,
            ExportKind::Word => ExportFmt::Word,
            ExportKind::Png => ExportFmt::Png,
        }),
        Effect::TabEdit(edit) => apply_tab_edit(win, edit, window, cx, ts),
        Effect::RemoveWorkspaceRoot => {
            apply_workspace_intent(win, WorkspaceIntent::RemoveActiveRoot, Some(window), cx);
        }
        Effect::CycleWorkspaceRoot => {
            apply_workspace_intent(win, WorkspaceIntent::CycleActiveRoot, Some(window), cx);
        }
        Effect::OpenModal(modal) => open_modal_with_focus(win, modal, window, cx),
        Effect::OpenWindow => {
            open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| MarkPureWindow::new(None, w, cx))
            })
            .detach_and_log_err(cx);
        }
        Effect::Quit => {
            win.save_session_tabs();
            cx.quit();
        }
        Effect::ImageChange(change) => {
            let Some(range) = win.active_image_hit.clone() else { return; };
            let align = match change {
                ImageChange::AlignLeft => markdown::ast::ImageAlign::Left,
                ImageChange::AlignCenter => markdown::ast::ImageAlign::Center,
                ImageChange::AlignRight => markdown::ast::ImageAlign::Right,
                ImageChange::AlignInline | ImageChange::Delete => markdown::ast::ImageAlign::Inline,
            };
            if let Some(t) = win.manager.active_tab_mut() {
                mp_editor::update_image_attrs(
                    t, range, None, align, change == ImageChange::Delete, ts,
                );
            }
        }
    }
    let _ = cmd;
}

fn apply_tab_edit(
    win: &mut MarkPureWindow,
    edit: TabEdit,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
    ts: u64,
) {
    match edit {
        TabEdit::Undo | TabEdit::Redo => {
            if let Some(t) = win.manager.active_tab_mut() {
                if edit == TabEdit::Undo { t.undo(); } else { t.redo(); }
            }
        }
        TabEdit::SelectSameWord => { if let Some(t) = win.manager.active_tab_mut() { select_same_word(t); } }
        TabEdit::SelectNextMatch => { if let Some(t) = win.manager.active_tab_mut() { select_next_match(t); } }
        TabEdit::SelectAllMatches => { if let Some(t) = win.manager.active_tab_mut() { select_all_matches(t); } }
        TabEdit::UndoLastCursor => { if let Some(t) = win.manager.active_tab_mut() { undo_last_cursor(t); } }
        TabEdit::ClearMultiCursor => { if let Some(t) = win.manager.active_tab_mut() { clear_multi_cursor(t); } }
        TabEdit::ColumnSelection => { if let Some(t) = win.manager.active_tab_mut() { demo_column_expand_down(t); } }
        TabEdit::Superscript => { if let Some(t) = win.manager.active_tab_mut() { toggle_inline_wrap(t, "^", ts); } }
        TabEdit::Subscript => { if let Some(t) = win.manager.active_tab_mut() { toggle_inline_wrap(t, "~", ts); } }
        TabEdit::MoveUp => { if let Some(t) = win.manager.active_tab_mut() { move_active_block(t, MoveDir::Up, ts); } }
        TabEdit::MoveDown => { if let Some(t) = win.manager.active_tab_mut() { move_active_block(t, MoveDir::Down, ts); } }
        TabEdit::UndoTreeGoToParent => {
            if let Some(t) = win.manager.active_tab_mut()
                && let Some((rope, sel)) = t.undo_tree.go_to_parent()
            {
                t.document.restore_rope(rope);
                t.selection = sel;
            }
        }
        TabEdit::UndoTreePruneCurrent => {
            if let Some(t) = win.manager.active_tab_mut() {
                let id = t.undo_tree.current_id.clone();
                if t.undo_tree.prune(&id) {
                    win.status_message = Some(win.tr("status.pruned_branch", "Pruned branch").to_string());
                } else {
                    win.status_message = Some(win.tr("status.cannot_prune", "Cannot prune root or active ancestor").to_string());
                }
            }
        }
        TabEdit::CopyAsMarkdown | TabEdit::CopyAsHtml | TabEdit::CopyAsPlain => {
            if let Some(t) = win.manager.active_tab() {
                let (text, key, fallback) = match edit {
                    TabEdit::CopyAsMarkdown => (copy_as_markdown(t), "status.copied_markdown", "Copied as Markdown"),
                    TabEdit::CopyAsHtml => (copy_as_html(t), "status.copied_html", "Copied as HTML"),
                    _ => (copy_as_plain(t), "status.copied_plain", "Copied as Plain Text"),
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                win.status_message = Some(win.tr(key, fallback).to_string());
            }
        }
        // 焦点跟着视图走：进源码模式直接落在源码区（切过去就能改）；离开时源码区不再
        // 绘制，它握着的焦点没人接，按键分发不到任何地方——交还编辑区。
        TabEdit::SetViewMode(mode) => {
            if let Some(t) = win.manager.active_tab_mut() { t.view_mode = mode; }
            use gpui_kit::Focusable as _;
            let source_focused = win.source_editor.read(cx).focus_handle(cx).is_focused(window);
            match mode {
                ViewMode::Source => win.source_editor.update(cx, |s, cx| s.focus(window, cx)),
                ViewMode::Wysiwyg | ViewMode::Preview if source_focused => win.focus_handle.focus(window, cx),
                _ => {}
            }
        }
        TabEdit::InsertMermaid => { if let Some(t) = win.manager.active_tab_mut() { insert_block_template(t, BlockTemplate::Mermaid, ts); } }
        TabEdit::InsertFrontmatter => { if let Some(t) = win.manager.active_tab_mut() { insert_block_template(t, BlockTemplate::Frontmatter, ts); } }
        TabEdit::InsertToc => { if let Some(t) = win.manager.active_tab_mut() { insert_block_template(t, BlockTemplate::Toc, ts); } }
        TabEdit::InsertFootnoteRef => { if let Some(t) = win.manager.active_tab_mut() { mp_editor::insert_inline_text(t, "[^1]", ts); } }
        TabEdit::InsertFold => { if let Some(t) = win.manager.active_tab_mut() { insert_block_template(t, BlockTemplate::FoldDetails, ts); } }
    }
    let _ = window;
}

pub fn toggle_inspector(win: &mut MarkPureWindow, tab: InspectorTab) {
    win.inspector_tab = if win.inspector_tab == Some(tab) { None } else { Some(tab) };
}

pub fn open_modal_with_focus(
    win: &mut MarkPureWindow,
    modal: ModalKind,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    let needs_input = matches!(
        modal,
        ModalKind::CommandPalette
            | ModalKind::QuickSwitcher
            | ModalKind::LinkPrompt
            | ModalKind::ImagePrompt
            | ModalKind::NewFilePrompt
            | ModalKind::NewFolderPrompt(_)
            | ModalKind::RenameFilePrompt(_)
    );
    let ph = match modal {
        ModalKind::QuickSwitcher => win.tr("palette.switcher_placeholder", "Type a file name...").to_string(),
        ModalKind::CommandPalette => win.tr("palette.placeholder", "Type a command...").to_string(),
        ModalKind::LinkPrompt | ModalKind::ImagePrompt => {
            win.tr("dialog.link_url_placeholder", "https://...").to_string()
        }
        _ => win.tr("palette.placeholder", "Type...").to_string(),
    };
    win.modal_query_input.update(cx, |s, cx| {
        s.set_placeholder(ph, window, cx);
        s.set_value("", window, cx);
        if needs_input {
            s.focus(window, cx);
        }
    });
    win.modal_selected_idx = 0;
    win.active_modal = Some(modal);
    cx.notify();
}

pub fn switch_lang(
    win: &mut MarkPureWindow,
    code: &str,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    win.config.set_language(Some(code.into()));
    win.mark_settings_saved();
    win.active_locale = code.to_string();
    win.translations = mt_core::i18n::get_translations(code);
    gpui_kit::component::set_locale(code);
    cx.set_menus(build_native_menus(&win.translations));
    win.refresh_input_placeholders(window, cx);
    win.layout_cache.clear();
    win.refresh_spellcheck();
    win.status_message = None;
    cx.notify();
}

pub fn open_file_dialog(win: &mut MarkPureWindow, window: &mut Window, cx: &mut Context<MarkPureWindow>) {
    if let Some(path) = FileDialog::new().add_filter("Markdown", &["md", "markdown", "txt"]).pick_file() {
        open_path_in_manager(win, &path, window, cx);
    }
}

pub fn open_folder_dialog(
    win: &mut MarkPureWindow,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    if let Some(dir) = FileDialog::new().pick_folder() {
        add_workspace_root(win, &dir, window, cx);
    }
}

/// 把一个目录加入工作区（已存在则不重复）。对话框路径与测试驱动共用。
pub fn add_workspace_root(
    win: &mut MarkPureWindow,
    dir: &Path,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    let root = mt_core::workspace_root::WorkspaceRoot::from_path(&dir.to_string_lossy());
    if !win.config.workspace_roots().iter().any(|r| r.path == root.path) {
        apply_workspace_intent(win, WorkspaceIntent::AddRoot { root }, Some(window), cx);
    }
}

pub fn open_path_in_manager(
    win: &mut MarkPureWindow,
    path: &Path,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) {
    let pstr = path.to_string_lossy().to_string();
    if win
        .manager
        .open_file(path, win.config.active_workspace_root_id.clone(), win.config.editor.soft_breaks, now_ms())
        .is_ok()
    {
        win.config.add_recent_file(&pstr);
        win.save_config_default();
        win.sync_source_editor_from_tab(window, cx);
        win.refresh_spellcheck();
        win.save_session_tabs();
    }
}

pub fn save_active_tab(win: &mut MarkPureWindow, save_as: bool, ts: u64) {
    let cfg = win.config.clone();
    let Some(tab) = win.manager.active_tab_mut() else { return; };
    let res = if save_as || tab.document.path().is_none() {
        let default_name = format!("{}.md", tab.document.file_name().trim_end_matches(".md"));
        let Some(path) = FileDialog::new().set_file_name(default_name).save_file() else { return; };
        save_tab_to(win, &path, &cfg, ts)
    } else {
        tab.save(&cfg, ts)
    };
    report_save_result(win, res);
}

/// 把活动标签页另存为指定路径（无对话框）。对话框路径与测试驱动共用。
/// 返回是否成功，失败时状态栏给出原因。
pub fn save_active_tab_as(win: &mut MarkPureWindow, path: &Path, cfg: &AppConfig, ts: u64) -> bool {
    let res = save_tab_to(win, path, cfg, ts);
    report_save_result(win, res.clone());
    res.is_ok()
}

/// 共同落盘 + 会话持久化；`save` 与 `save_as` 的差别只剩路径来源。
fn save_tab_to(win: &mut MarkPureWindow, path: &Path, cfg: &AppConfig, ts: u64) -> Result<Option<LintReport>, String> {
    let Some(tab) = win.manager.active_tab_mut() else { return Ok(None) };
    let r = tab.save_as(path, cfg, ts);
    win.save_session_tabs();
    r
}

fn report_save_result(win: &mut MarkPureWindow, res: Result<Option<LintReport>, String>) {
    match res {
        Ok(Some(rep)) if rep.trimmed_lines > 0 || rep.collapsed_runs > 0 || rep.added_final_newline => {
            win.last_saved_ms = Some(now_ms());
            win.status_message = Some(win.tr("status.saved_linted", "Saved & formatted").to_string());
        }
        Ok(_) => {
            win.last_saved_ms = Some(now_ms());
            win.status_message = Some(win.tr("status.saved_just_now", "Saved").to_string());
        }
        Err(e) => {
            win.status_message = Some(win.tr_fmt("status.save_error", "Save failed: {error}", &[("error", &e)]));
        }
    }
}

#[derive(Clone, Copy)]
pub enum ExportFmt {
    Html,
    Pdf,
    Word,
    Png,
}

pub fn export_active(win: &mut MarkPureWindow, fmt: ExportFmt) {
    let Some(tab) = win.manager.active_tab() else { return; };
    let title = tab.document.file_name().trim_end_matches(".md").to_string();
    let (ext, fname) = match fmt {
        ExportFmt::Html => ("html", format!("{title}.html")),
        ExportFmt::Pdf => ("pdf", format!("{title}.pdf")),
        ExportFmt::Word => ("docx", format!("{title}.docx")),
        ExportFmt::Png => ("png", format!("{title}.png")),
    };
    let Some(dest) = FileDialog::new().add_filter(ext, &[ext]).set_file_name(fname).save_file() else {
        return;
    };
    export_active_to(win, fmt, &dest);
}

/// 把活动文档导出到指定路径（无对话框）。对话框路径与测试驱动共用。
pub fn export_active_to(win: &mut MarkPureWindow, fmt: ExportFmt, dest: &Path) {
    let Some(tab) = win.manager.active_tab() else { return; };
    let title = tab.document.file_name().trim_end_matches(".md").to_string();
    let md = tab.document.text_normalized();
    let source_path = tab.document.path().map(|p| p.to_string_lossy().to_string());
    let dest_str = dest.to_string_lossy().to_string();
    let res: Result<(), String> = match fmt {
        ExportFmt::Html => {
            let html = export::export_html(&md, &title, None);
            std::fs::write(dest, html).map_err(|e| e.to_string())
        }
        ExportFmt::Pdf => export::export_pdf(&md, &title, &dest_str, source_path.as_deref()),
        ExportFmt::Word => export::export_word(&md, &title)
            .and_then(|bytes| std::fs::write(dest, bytes).map_err(|e| e.to_string())),
        ExportFmt::Png => export::export_png_from_markdown(&md, Some(win.config.theme), &dest_str),
    };
    win.status_message = Some(match res {
        Ok(()) => win.tr_fmt("status.exported_to", "Exported to {path}", &[("path", &dest_str)]),
        Err(e) => win.tr_fmt("status.export_failed", "Export failed: {error}", &[("error", &e)]),
    });
}

pub fn tear_off_tab_into_new_window(win: &mut MarkPureWindow, tab_id: String, cx: &mut Context<MarkPureWindow>) {
    if let Some(tab_opt) = win.manager.close_tab(&tab_id) {
        win.save_session_tabs();
        open_window(WindowOptions::default(), cx, |w, cx| {
            cx.new(|cx| MarkPureWindow::new(Some(tab_opt), w, cx))
        })
        .detach_and_log_err(cx);
        cx.notify();
    }
}
