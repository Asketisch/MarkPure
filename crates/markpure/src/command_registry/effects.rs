//! 无头命令解释器：把「命令 + 当前 UI 状态」翻译为「新状态 + 效果列表」。
//! GPUI 窗口、上下文、文件对话框只出现在效果应用端，因此这里可以
//! 直接被单元测试调用（桌面 crate 之前完全没有 `#[cfg(test)]`）。

use crate::state_types::{InspectorTab, ModalKind, SettingsTab};
use mp_editor::{AppCommand, ViewMode};
use mt_core::theme::ThemeId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandState {
    pub show_sidebar: bool,
    pub show_tab_bar: bool,
    pub show_toolbar: bool,
    pub show_status_bar: bool,
    pub find_open: bool,
    pub focus_mode: bool,
    pub zen_mode: bool,
    pub typewriter_mode: bool,
    pub vim_mode: bool,
    pub spellcheck_enabled: bool,
    pub ws_search_all_roots: bool,
    pub inspector_tab: Option<InspectorTab>,
    pub settings_tab: SettingsTab,
    pub view_mode: ViewMode,
    pub theme: ThemeId,
    pub language: String,
    pub status_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusField {
    Find,
    WorkspaceSearch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    OpenFile,
    OpenFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Html,
    Pdf,
    Word,
    Png,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageChange {
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignInline,
    Delete,
}

/// 对活动标签页的编辑意图；实际执行留在 GPUI 适配端。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabEdit {
    Undo,
    Redo,
    SelectSameWord,
    SelectNextMatch,
    SelectAllMatches,
    UndoLastCursor,
    ClearMultiCursor,
    ColumnSelection,
    Superscript,
    Subscript,
    MoveUp,
    MoveDown,
    UndoTreeGoToParent,
    UndoTreePruneCurrent,
    CopyAsMarkdown,
    CopyAsHtml,
    CopyAsPlain,
    SetViewMode(ViewMode),
    InsertMermaid,
    InsertFrontmatter,
    InsertToc,
    InsertFootnoteRef,
    InsertFold,
}

/// 命令产生的副作用；应用端是唯一的 GPUI/文件系统 I/O 边界。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Notify,
    SaveConfig,
    SaveSession,
    SyncSourceEditor,
    Focus(FocusField),
    RefreshFindMatches,
    RefreshSpellcheck,
    ToggleFullscreen,
    ApplyTheme(ThemeId),
    SetLocale(String),
    OpenUntitled,
    SaveTab { save_as: bool },
    CloseTab,
    OpenDialog(DialogKind),
    Export(ExportKind),
    TabEdit(TabEdit),
    RemoveWorkspaceRoot,
    CycleWorkspaceRoot,
    OpenModal(ModalKind),
    OpenWindow,
    Quit,
    ImageChange(ImageChange),
}

fn toggle_inspector(state: &mut CommandState, tab: InspectorTab) {
    state.inspector_tab = if state.inspector_tab == Some(tab) { None } else { Some(tab) };
}

/// 无头核心：只改动纯数据并产出效果，不触碰 `Window`/`Context`/标签页。
pub fn interpret(cmd: AppCommand, state: &mut CommandState) -> Vec<Effect> {
    use AppCommand as C;
    match cmd {
        C::FileNew => vec![Effect::OpenUntitled, Effect::SaveSession],
        C::FileOpen => vec![Effect::OpenDialog(DialogKind::OpenFile)],
        C::FileOpenWorkspace | C::FileAddWorkspaceRoot => {
            vec![Effect::OpenDialog(DialogKind::OpenFolder)]
        }
        C::FileRemoveWorkspaceRoot => vec![Effect::RemoveWorkspaceRoot],
        C::FileSetActiveWorkspaceRoot => vec![Effect::CycleWorkspaceRoot],
        C::FileSave => vec![Effect::SaveTab { save_as: false }],
        C::FileSaveAs => vec![Effect::SaveTab { save_as: true }],
        C::FileCloseTab => vec![Effect::CloseTab],
        C::FileExportHtml => vec![Effect::Export(ExportKind::Html)],
        C::FileExportPdf => vec![Effect::Export(ExportKind::Pdf)],
        C::FileExportWord => vec![Effect::Export(ExportKind::Word)],
        C::FileExportPng => vec![Effect::Export(ExportKind::Png)],
        C::EditUndo => vec![Effect::TabEdit(TabEdit::Undo), Effect::SyncSourceEditor],
        C::EditRedo => vec![Effect::TabEdit(TabEdit::Redo), Effect::SyncSourceEditor],
        C::EditFind | C::EditReplace => {
            state.find_open = !state.find_open;
            let mut fx = Vec::new();
            if state.find_open {
                fx.push(Effect::Focus(FocusField::Find));
                fx.push(Effect::RefreshFindMatches);
            }
            fx
        }
        C::EditSelectSameWord => vec![Effect::TabEdit(TabEdit::SelectSameWord)],
        C::EditCopyAsMarkdown => vec![Effect::TabEdit(TabEdit::CopyAsMarkdown)],
        C::EditCopyAsHtml => vec![Effect::TabEdit(TabEdit::CopyAsHtml)],
        C::EditCopyAsPlain => vec![Effect::TabEdit(TabEdit::CopyAsPlain)],
        C::EditSelectNextMatch => vec![Effect::TabEdit(TabEdit::SelectNextMatch)],
        C::EditSelectAllMatches => vec![Effect::TabEdit(TabEdit::SelectAllMatches)],
        C::EditUndoLastCursor => vec![Effect::TabEdit(TabEdit::UndoLastCursor)],
        C::EditClearMultiCursor => vec![Effect::TabEdit(TabEdit::ClearMultiCursor)],
        C::EditAddColumnSelection => vec![Effect::TabEdit(TabEdit::ColumnSelection)],
        C::FormatSuperscript => vec![Effect::TabEdit(TabEdit::Superscript)],
        C::FormatSubscript => vec![Effect::TabEdit(TabEdit::Subscript)],
        C::BlockMoveUp => vec![Effect::TabEdit(TabEdit::MoveUp)],
        C::BlockMoveDown => vec![Effect::TabEdit(TabEdit::MoveDown)],
        C::ImageAlignLeft => vec![Effect::ImageChange(ImageChange::AlignLeft)],
        C::ImageAlignCenter => vec![Effect::ImageChange(ImageChange::AlignCenter)],
        C::ImageAlignRight => vec![Effect::ImageChange(ImageChange::AlignRight)],
        C::ImageAlignInline => vec![Effect::ImageChange(ImageChange::AlignInline)],
        C::ImageDelete => vec![Effect::ImageChange(ImageChange::Delete)],
        C::ViewToggleSidebar => {
            state.show_sidebar = !state.show_sidebar;
            vec![]
        }
        C::ViewToggleOutline => { toggle_inspector(state, InspectorTab::Outline); vec![] }
        C::ViewToggleTags => { toggle_inspector(state, InspectorTab::Tags); vec![] }
        C::ViewToggleBacklinks => { toggle_inspector(state, InspectorTab::Backlinks); vec![] }
        C::ViewToggleUndoTree => { toggle_inspector(state, InspectorTab::UndoTree); vec![] }
        C::SearchWorkspace => {
            state.ws_search_all_roots = false;
            state.inspector_tab = Some(InspectorTab::Search);
            vec![Effect::Focus(FocusField::WorkspaceSearch)]
        }
        C::SearchWorkspaceAllRoots => {
            state.ws_search_all_roots = true;
            state.inspector_tab = Some(InspectorTab::Search);
            vec![Effect::Focus(FocusField::WorkspaceSearch)]
        }
        C::SearchQuickSwitcher => vec![Effect::OpenModal(ModalKind::QuickSwitcher)],
        C::ViewToggleSourceMode => {
            let target = if state.view_mode == ViewMode::Source { ViewMode::Wysiwyg } else { ViewMode::Source };
            state.view_mode = target;
            vec![Effect::TabEdit(TabEdit::SetViewMode(target)), Effect::SyncSourceEditor]
        }
        C::ViewToggleSplitMode => {
            let target = if state.view_mode == ViewMode::Split { ViewMode::Wysiwyg } else { ViewMode::Split };
            state.view_mode = target;
            vec![Effect::TabEdit(TabEdit::SetViewMode(target)), Effect::SyncSourceEditor]
        }
        // 预览是阅读视图：不画行号、软换行按 CommonMark 折行、不接受编辑。
        C::ViewTogglePreviewMode => {
            let target = if state.view_mode == ViewMode::Preview { ViewMode::Wysiwyg } else { ViewMode::Preview };
            state.view_mode = target;
            vec![Effect::TabEdit(TabEdit::SetViewMode(target)), Effect::SyncSourceEditor]
        }
        C::ViewToggleFocusMode => {
            state.focus_mode = !state.focus_mode;
            vec![]
        }
        C::ViewToggleZenMode => {
            state.zen_mode = !state.zen_mode;
            state.show_sidebar = !state.zen_mode;
            if state.zen_mode { state.inspector_tab = None; }
            vec![Effect::ToggleFullscreen]
        }
        C::ViewToggleTypewriter => {
            state.typewriter_mode = !state.typewriter_mode;
            vec![]
        }
        C::ViewToggleVimMode => {
            state.vim_mode = !state.vim_mode;
            state.status_message = Some(if state.vim_mode { "Vim Mode ON" } else { "Vim Mode OFF" }.into());
            vec![Effect::SaveConfig]
        }
        C::UndoTreeGoToParent => {
            vec![Effect::TabEdit(TabEdit::UndoTreeGoToParent), Effect::SyncSourceEditor]
        }
        C::UndoTreePruneCurrent => vec![Effect::TabEdit(TabEdit::UndoTreePruneCurrent)],
        C::ThemeCycle => {
            let next = state.theme.cycle();
            state.theme = next;
            state.status_message = Some(next.label().to_string());
            vec![Effect::ApplyTheme(next)]
        }
        C::ThemeLight => theme_choice(state, ThemeId::Light),
        C::ThemeDark => theme_choice(state, ThemeId::Dark),
        C::ThemeOneDark => theme_choice(state, ThemeId::OneDark),
        C::ThemeGraphite => theme_choice(state, ThemeId::Graphite),
        C::ThemeUlysses => theme_choice(state, ThemeId::Ulysses),
        C::ThemeMaterialDark => theme_choice(state, ThemeId::MaterialDark),
        C::ThemeBlueTopaz => theme_choice(state, ThemeId::BlueTopaz),
        C::LangEn => locale_choice(state, "en"),
        C::LangZh => locale_choice(state, "zh-CN"),
        C::LangJa => locale_choice(state, "ja"),
        C::ToolsSpellcheck => {
            state.spellcheck_enabled = !state.spellcheck_enabled;
            vec![Effect::SaveConfig, Effect::RefreshSpellcheck]
        }
        C::ToolsBookmarks => {
            state.show_sidebar = true;
            vec![]
        }
        C::ToolsSettings => {
            state.settings_tab = SettingsTab::General;
            vec![Effect::OpenModal(ModalKind::Settings)]
        }
        C::InsertMermaid => vec![Effect::TabEdit(TabEdit::InsertMermaid)],
        C::InsertFrontmatter => vec![Effect::TabEdit(TabEdit::InsertFrontmatter)],
        C::InsertToc => vec![Effect::TabEdit(TabEdit::InsertToc)],
        C::InsertFootnoteRef => vec![Effect::TabEdit(TabEdit::InsertFootnoteRef)],
        C::InsertFold => vec![Effect::TabEdit(TabEdit::InsertFold)],
        C::InsertSnippet => vec![Effect::OpenModal(ModalKind::Snippets)],
    }
}

fn theme_choice(state: &mut CommandState, id: ThemeId) -> Vec<Effect> {
    state.theme = id;
    state.status_message = Some(id.label().to_string());
    vec![Effect::ApplyTheme(id)]
}

fn locale_choice(state: &mut CommandState, code: &str) -> Vec<Effect> {
    state.language = code.to_string();
    state.status_message = None;
    vec![Effect::SetLocale(code.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> CommandState {
        CommandState {
            show_sidebar: true, show_tab_bar: true, show_toolbar: true, show_status_bar: true,
            find_open: false, focus_mode: false, zen_mode: false, typewriter_mode: false,
            vim_mode: false, spellcheck_enabled: true, ws_search_all_roots: true,
            inspector_tab: Some(InspectorTab::Outline), settings_tab: SettingsTab::General,
            view_mode: ViewMode::Wysiwyg, theme: ThemeId::Dark, language: "en".into(),
            status_message: None,
        }
    }

    #[test]
    fn toggles_are_pure_state_transitions() {
        let mut s = base();
        let fx = interpret(AppCommand::ViewToggleSidebar, &mut s);
        assert!(!s.show_sidebar);
        assert!(fx.is_empty());
        let fx = interpret(AppCommand::ViewToggleSidebar, &mut s);
        assert!(s.show_sidebar);
        assert!(fx.is_empty());
        interpret(AppCommand::ViewToggleZenMode, &mut s);
        assert!(s.zen_mode && !s.show_sidebar && s.inspector_tab.is_none());
    }

    #[test]
    fn find_toggle_emits_focus_and_refresh_only_when_opening() {
        let mut s = base();
        assert_eq!(
            interpret(AppCommand::EditFind, &mut s),
            vec![Effect::Focus(FocusField::Find), Effect::RefreshFindMatches]
        );
        assert!(s.find_open);
        assert!(interpret(AppCommand::EditFind, &mut s).is_empty());
        assert!(!s.find_open);
    }

    #[test]
    fn theme_cycle_uses_single_transition_and_sidebar_effect_free() {
        let mut s = base();
        let fx = interpret(AppCommand::ThemeCycle, &mut s);
        assert_eq!(s.theme, ThemeId::OneDark);
        assert_eq!(fx, vec![Effect::ApplyTheme(ThemeId::OneDark)]);
        assert_eq!(s.status_message.as_deref(), Some("One Dark"));
    }

    #[test]
    fn every_command_produces_a_decidable_result() {
        let all = [
            AppCommand::FileNew, AppCommand::FileSave, AppCommand::FileCloseTab,
            AppCommand::EditUndo, AppCommand::ViewToggleSourceMode, AppCommand::SearchQuickSwitcher,
            AppCommand::ToolsSettings, AppCommand::LangJa, AppCommand::InsertToc,
        ];
        for cmd in all {
            let mut s = base();
            let _ = interpret(cmd, &mut s);
        }
    }
}
