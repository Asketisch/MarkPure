//! 命令 join 的私有实现数据：id / 别名 / 强类型命令 / GPUI 动作 /
//! 加速器键 / 菜单槽位 / 处理器种类 全部在一张表里表达。
//! 其他模块只通过 [`crate::command_registry`] 的 seam 访问。

use super::actions::*;
use gpui_kit::Action;
use mp_editor::AppCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    Global,
    Wysiwyg,
}

/// 处理器种类。`AppCommand` 走通用执行器，其余是 GPUI 专有的
/// 内联格式、剪贴板、纯 UI 开关与新窗口/退出。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handler {
    AppCommand,
    Inline(&'static str),
    Copy,
    Cut,
    Paste,
    SelectAll,
    ToggleTabBar,
    ToggleToolbar,
    ToggleStatusBar,
    Palette,
    NewWindow,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuSlot {
    Action(&'static str),
    Separator,
    Services,
}

#[derive(Clone, Copy)]
pub(crate) struct MenuLayout {
    pub name_key: &'static str,
    pub name_fallback: &'static str,
    pub slots: &'static [MenuSlot],
}

pub(crate) struct Entry {
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub cmd: Option<AppCommand>,
    pub action: fn() -> Box<dyn Action>,
    /// 指向 `mt_core::keymap::default_accelerator` 的键；`None` 表示无绑定。
    pub accel_key: Option<&'static str>,
    pub scope: Scope,
    pub handler: Handler,
    /// `(菜单标题 key, 菜单标题 fallback)`；`None` 表示不在菜单栏。
    pub menu: Option<(&'static str, &'static str)>,
}

macro_rules! e {
    ($id:literal, $cmd:expr, $action:ident, $accel:expr, $scope:ident, $handler:expr, $menu:expr) => {
        Entry {
            id: $id,
            aliases: &[],
            cmd: $cmd,
            action: || Box::new($action),
            accel_key: $accel,
            scope: Scope::$scope,
            handler: $handler,
            menu: $menu,
        }
    };
    ($id:literal, [$($alias:literal),+], $cmd:expr, $action:ident, $accel:expr, $scope:ident, $handler:expr, $menu:expr) => {
        Entry {
            id: $id,
            aliases: &[$($alias),+],
            cmd: $cmd,
            action: || Box::new($action),
            accel_key: $accel,
            scope: Scope::$scope,
            handler: $handler,
            menu: $menu,
        }
    };
}

/// 单条 join 记录。`Some(AppCommand::X)` 表示该动作由通用执行器分发。
pub(crate) const COMMANDS: &[Entry] = &[
    e!("file.new", Some(AppCommand::FileNew), FileNew, Some("file.new"), Global, Handler::AppCommand, Some(("menu.new_file", "New File"))),
    e!("file.open", Some(AppCommand::FileOpen), FileOpen, Some("file.open"), Global, Handler::AppCommand, Some(("menu.open_file", "Open File..."))),
    e!("file.open_workspace", Some(AppCommand::FileOpenWorkspace), FileOpenWorkspace, Some("file.open_workspace"), Global, Handler::AppCommand, Some(("menu.open_folder", "Open Folder..."))),
    e!("file.save", Some(AppCommand::FileSave), FileSave, Some("file.save"), Global, Handler::AppCommand, Some(("menu.save", "Save"))),
    e!("file.save_as", Some(AppCommand::FileSaveAs), FileSaveAs, Some("file.save_as"), Global, Handler::AppCommand, Some(("menu.save_as", "Save As..."))),
    e!("file.close_tab", Some(AppCommand::FileCloseTab), FileCloseTab, Some("file.close_tab"), Global, Handler::AppCommand, Some(("menu.close_tab", "Close Tab"))),
    e!("file.export_html", Some(AppCommand::FileExportHtml), FileExportHtml, None, Global, Handler::AppCommand, Some(("menu.export_html", "Export HTML"))),
    e!("file.export_pdf", Some(AppCommand::FileExportPdf), FileExportPdf, None, Global, Handler::AppCommand, Some(("menu.export_pdf", "Export PDF"))),
    e!("file.export_word", Some(AppCommand::FileExportWord), FileExportWord, None, Global, Handler::AppCommand, Some(("menu.export_word", "Export Word"))),
    e!("file.export_png", Some(AppCommand::FileExportPng), FileExportPng, None, Global, Handler::AppCommand, Some(("menu.export_png", "Export PNG"))),
    e!("edit.undo", Some(AppCommand::EditUndo), EditUndo, Some("edit.undo"), Wysiwyg, Handler::AppCommand, Some(("menu.undo", "Undo"))),
    e!("edit.redo", Some(AppCommand::EditRedo), EditRedo, Some("edit.redo"), Wysiwyg, Handler::AppCommand, Some(("menu.redo", "Redo"))),
    e!("edit.copy", None, EditCopy, Some("edit.copy"), Wysiwyg, Handler::Copy, Some(("menu.copy", "Copy"))),
    e!("edit.cut", None, EditCut, Some("edit.cut"), Wysiwyg, Handler::Cut, Some(("menu.cut", "Cut"))),
    e!("edit.paste", None, EditPaste, Some("edit.paste"), Wysiwyg, Handler::Paste, Some(("menu.paste", "Paste"))),
    e!("edit.select_all", None, EditSelectAll, Some("edit.select_all"), Wysiwyg, Handler::SelectAll, Some(("menu.select_all", "Select All"))),
    e!("edit.find", Some(AppCommand::EditFind), EditFind, Some("edit.find"), Global, Handler::AppCommand, Some(("menu.find", "Find"))),
    e!("edit.replace", ["edit.find_replace"], Some(AppCommand::EditReplace), EditReplace, Some("edit.find_replace"), Global, Handler::AppCommand, Some(("menu.replace", "Replace"))),
    e!("edit.select_next_match", Some(AppCommand::EditSelectNextMatch), EditSelectNextMatch, Some("edit.select_next_match"), Wysiwyg, Handler::AppCommand, Some(("cmd.edit.select_next_match", "Select Next Match"))),
    e!("edit.select_all_matches", Some(AppCommand::EditSelectAllMatches), EditSelectAllMatches, Some("edit.select_all_matches"), Wysiwyg, Handler::AppCommand, Some(("cmd.edit.select_all_matches", "Select All Matches"))),
    e!("edit.undo_last_cursor", Some(AppCommand::EditUndoLastCursor), EditUndoLastCursor, Some("edit.undo_last_cursor"), Wysiwyg, Handler::AppCommand, None),
    e!("edit.clear_multi_cursor", Some(AppCommand::EditClearMultiCursor), EditClearMultiCursor, None, Wysiwyg, Handler::AppCommand, None),
    e!("edit.add_column_selection", Some(AppCommand::EditAddColumnSelection), EditAddColumnSelection, None, Wysiwyg, Handler::AppCommand, None),
    e!("format.bold", None, FormatBold, Some("format.bold"), Wysiwyg, Handler::Inline("**"), None),
    e!("format.italic", None, FormatItalic, Some("format.italic"), Wysiwyg, Handler::Inline("*"), None),
    e!("format.code", None, FormatCode, Some("format.code"), Wysiwyg, Handler::Inline("`"), None),
    e!("format.strike", None, FormatStrike, Some("format.strikethrough"), Wysiwyg, Handler::Inline("~~"), None),
    e!("format.highlight", None, FormatHighlight, None, Wysiwyg, Handler::Inline("=="), None),
    e!("format.superscript", Some(AppCommand::FormatSuperscript), FormatSuperscript, None, Wysiwyg, Handler::AppCommand, None),
    e!("format.subscript", Some(AppCommand::FormatSubscript), FormatSubscript, None, Wysiwyg, Handler::AppCommand, None),
    e!("block.move_up", Some(AppCommand::BlockMoveUp), BlockMoveUp, Some("block.move_up"), Wysiwyg, Handler::AppCommand, Some(("cmd.block.move_up", "Move Block Up"))),
    e!("block.move_down", Some(AppCommand::BlockMoveDown), BlockMoveDown, Some("block.move_down"), Wysiwyg, Handler::AppCommand, Some(("cmd.block.move_down", "Move Block Down"))),
    e!("view.toggle_sidebar", Some(AppCommand::ViewToggleSidebar), ViewToggleSidebar, Some("view.toggle_sidebar"), Global, Handler::AppCommand, Some(("menu.toggle_sidebar", "Toggle Sidebar"))),
    e!("view.toggle_tab_bar", None, ViewToggleTabBar, None, Global, Handler::ToggleTabBar, Some(("view.toggle_tab_bar", "Toggle Tab Bar"))),
    e!("view.toggle_toolbar", None, ViewToggleToolbar, None, Global, Handler::ToggleToolbar, Some(("view.toggle_toolbar", "Toggle Toolbar"))),
    e!("view.toggle_status_bar", None, ViewToggleStatusBar, None, Global, Handler::ToggleStatusBar, Some(("view.toggle_status_bar", "Toggle Status Bar"))),
    e!("view.toggle_outline", Some(AppCommand::ViewToggleOutline), ViewToggleOutline, None, Global, Handler::AppCommand, Some(("menu.toggle_outline", "Toggle Outline"))),
    e!("view.toggle_tags", Some(AppCommand::ViewToggleTags), ViewToggleTags, None, Global, Handler::AppCommand, Some(("menu.toggle_tags", "Toggle Tags"))),
    e!("view.toggle_backlinks", Some(AppCommand::ViewToggleBacklinks), ViewToggleBacklinks, None, Global, Handler::AppCommand, Some(("menu.toggle_backlinks", "Toggle Backlinks"))),
    e!("view.toggle_undo_tree", Some(AppCommand::ViewToggleUndoTree), ViewToggleUndoTree, Some("view.toggle_undo_tree"), Global, Handler::AppCommand, Some(("menu.toggle_undo_tree", "Toggle Undo Tree"))),
    e!("view.toggle_source_mode", ["view.source_mode"], Some(AppCommand::ViewToggleSourceMode), ViewToggleSourceMode, Some("view.source_mode"), Global, Handler::AppCommand, Some(("menu.source_mode", "Source Mode"))),
    e!("view.toggle_split_mode", Some(AppCommand::ViewToggleSplitMode), ViewToggleSplitMode, None, Global, Handler::AppCommand, Some(("menu.split_view", "Split View"))),
    e!("view.toggle_focus_mode", Some(AppCommand::ViewToggleFocusMode), ViewToggleFocusMode, None, Global, Handler::AppCommand, Some(("menu.focus_mode", "Focus Mode"))),
    e!("view.toggle_zen_mode", Some(AppCommand::ViewToggleZenMode), ViewToggleZenMode, Some("view.toggle_zen_mode"), Global, Handler::AppCommand, Some(("menu.zen_mode", "Zen Mode"))),
    e!("view.toggle_typewriter", Some(AppCommand::ViewToggleTypewriter), ViewToggleTypewriter, None, Global, Handler::AppCommand, Some(("menu.typewriter", "Typewriter Scroll"))),
    e!("view.toggle_vim_mode", Some(AppCommand::ViewToggleVimMode), ViewToggleVimMode, Some("view.toggle_vim_mode"), Global, Handler::AppCommand, Some(("menu.vim_mode", "Vim Mode"))),
    e!("undoTree.go_to_parent", Some(AppCommand::UndoTreeGoToParent), UndoTreeGoToParent, Some("undoTree.go_to_parent"), Wysiwyg, Handler::AppCommand, None),
    e!("undoTree.prune_current", Some(AppCommand::UndoTreePruneCurrent), UndoTreePruneCurrent, Some("undoTree.prune_current"), Wysiwyg, Handler::AppCommand, None),
    e!("search.workspace", ["workspace.search"], Some(AppCommand::SearchWorkspace), SearchWorkspace, Some("workspace.search"), Global, Handler::AppCommand, Some(("menu.global_search", "Search in Workspace"))),
    e!("search.quick_switcher", Some(AppCommand::SearchQuickSwitcher), SearchQuickSwitcher, Some("search.quick_switcher"), Global, Handler::AppCommand, Some(("menu.quick_switcher", "Quick Switcher..."))),
    e!("tools.command_palette", None, OpenCommandPalette, Some("tools.command_palette"), Global, Handler::Palette, Some(("menu.command_palette", "Command Palette..."))),
    e!("tools.settings", Some(AppCommand::ToolsSettings), OpenSettings, Some("tools.settings"), Global, Handler::AppCommand, Some(("menu.settings", "Settings..."))),
    e!("insert.snippet", Some(AppCommand::InsertSnippet), OpenSnippets, None, Global, Handler::AppCommand, None),
    // 命令面板可达、无菜单槽位的命令。不需要 GPUI 动作（不进键位/菜单栏），
    // 但要出现在 join 表里，保证 id → 处理器 的覆盖完整。
    e!("file.add_workspace_root", Some(AppCommand::FileAddWorkspaceRoot), FileAddWorkspaceRootStub, None, Global, Handler::AppCommand, None),
    e!("file.remove_workspace_root", Some(AppCommand::FileRemoveWorkspaceRoot), FileRemoveWorkspaceRootStub, None, Global, Handler::AppCommand, None),
    e!("file.set_active_workspace_root", Some(AppCommand::FileSetActiveWorkspaceRoot), FileSetActiveWorkspaceRootStub, None, Global, Handler::AppCommand, None),
    e!("edit.select_same_word", Some(AppCommand::EditSelectSameWord), EditSelectSameWordStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("edit.copy_as_markdown", Some(AppCommand::EditCopyAsMarkdown), EditCopyAsMarkdownStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("edit.copy_as_html", Some(AppCommand::EditCopyAsHtml), EditCopyAsHtmlStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("edit.copy_as_plain", Some(AppCommand::EditCopyAsPlain), EditCopyAsPlainStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("image.align_left", Some(AppCommand::ImageAlignLeft), ImageAlignLeftStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("image.align_center", Some(AppCommand::ImageAlignCenter), ImageAlignCenterStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("image.align_right", Some(AppCommand::ImageAlignRight), ImageAlignRightStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("image.align_inline", Some(AppCommand::ImageAlignInline), ImageAlignInlineStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("image.delete", Some(AppCommand::ImageDelete), ImageDeleteStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("search.workspace_all_roots", Some(AppCommand::SearchWorkspaceAllRoots), SearchWorkspaceAllRootsStub, None, Global, Handler::AppCommand, None),
    e!("theme.light", Some(AppCommand::ThemeLight), ThemeLightStub, None, Global, Handler::AppCommand, None),
    e!("theme.dark", Some(AppCommand::ThemeDark), ThemeDarkStub, None, Global, Handler::AppCommand, None),
    e!("theme.one_dark", Some(AppCommand::ThemeOneDark), ThemeOneDarkStub, None, Global, Handler::AppCommand, None),
    e!("theme.graphite", Some(AppCommand::ThemeGraphite), ThemeGraphiteStub, None, Global, Handler::AppCommand, None),
    e!("theme.ulysses", Some(AppCommand::ThemeUlysses), ThemeUlyssesStub, None, Global, Handler::AppCommand, None),
    e!("theme.material_dark", Some(AppCommand::ThemeMaterialDark), ThemeMaterialDarkStub, None, Global, Handler::AppCommand, None),
    e!("theme.blue_topaz", Some(AppCommand::ThemeBlueTopaz), ThemeBlueTopazStub, None, Global, Handler::AppCommand, None),
    e!("lang.en", Some(AppCommand::LangEn), LangEnStub, None, Global, Handler::AppCommand, None),
    e!("lang.zh", Some(AppCommand::LangZh), LangZhStub, None, Global, Handler::AppCommand, None),
    e!("lang.ja", Some(AppCommand::LangJa), LangJaStub, None, Global, Handler::AppCommand, None),
    e!("tools.spellcheck", Some(AppCommand::ToolsSpellcheck), ToolsSpellcheckStub, None, Global, Handler::AppCommand, None),
    e!("tools.bookmarks", Some(AppCommand::ToolsBookmarks), ToolsBookmarksStub, None, Global, Handler::AppCommand, None),
    e!("insert.mermaid", Some(AppCommand::InsertMermaid), InsertMermaidStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("insert.frontmatter", Some(AppCommand::InsertFrontmatter), InsertFrontmatterStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("insert.toc", Some(AppCommand::InsertToc), InsertTocStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("insert.footnote_ref", Some(AppCommand::InsertFootnoteRef), InsertFootnoteRefStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("insert.fold", Some(AppCommand::InsertFold), InsertFoldStub, None, Wysiwyg, Handler::AppCommand, None),
    e!("view.toggle_preview", Some(AppCommand::ViewTogglePreviewMode), ViewTogglePreviewModeStub, None, Global, Handler::AppCommand, Some(("menu.preview_mode", "Preview Mode"))),
    e!("theme.cycle", ["view.cycle_theme"], Some(AppCommand::ThemeCycle), ThemeCycle, Some("view.cycle_theme"), Global, Handler::AppCommand, Some(("menu.cycle_theme", "Cycle Theme"))),
    e!("app.new_window", None, NewWindow, None, Global, Handler::NewWindow, Some(("menu.new_window", "New Window"))),
    e!("app.quit", None, QuitApp, Some("app.quit"), Global, Handler::Quit, Some(("menu.quit", "Quit MarkPure"))),
];

pub(crate) const MENUS: &[MenuLayout] = &[
    MenuLayout {
        name_key: "MarkPure",
        name_fallback: "MarkPure",
        slots: &[
            MenuSlot::Action("tools.settings"), MenuSlot::Separator, MenuSlot::Services,
            MenuSlot::Separator, MenuSlot::Action("app.quit"),
        ],
    },
    MenuLayout {
        name_key: "menu.file",
        name_fallback: "File",
        slots: &[
            MenuSlot::Action("file.new"), MenuSlot::Action("app.new_window"), MenuSlot::Separator,
            MenuSlot::Action("file.open"), MenuSlot::Action("file.open_workspace"), MenuSlot::Separator,
            MenuSlot::Action("file.save"), MenuSlot::Action("file.save_as"), MenuSlot::Action("file.close_tab"),
            MenuSlot::Separator, MenuSlot::Action("file.export_html"), MenuSlot::Action("file.export_pdf"),
            MenuSlot::Action("file.export_word"), MenuSlot::Action("file.export_png"),
        ],
    },
    MenuLayout {
        name_key: "menu.edit",
        name_fallback: "Edit",
        slots: &[
            MenuSlot::Action("edit.undo"), MenuSlot::Action("edit.redo"), MenuSlot::Separator,
            MenuSlot::Action("edit.cut"), MenuSlot::Action("edit.copy"), MenuSlot::Action("edit.paste"),
            MenuSlot::Action("edit.select_all"), MenuSlot::Separator,
            MenuSlot::Action("edit.find"), MenuSlot::Action("edit.replace"), MenuSlot::Action("search.workspace"),
            MenuSlot::Separator, MenuSlot::Action("edit.select_next_match"), MenuSlot::Action("edit.select_all_matches"),
            MenuSlot::Action("block.move_up"), MenuSlot::Action("block.move_down"),
        ],
    },
    MenuLayout {
        name_key: "menu.view",
        name_fallback: "View",
        slots: &[
            MenuSlot::Action("tools.command_palette"), MenuSlot::Action("search.quick_switcher"), MenuSlot::Separator,
            MenuSlot::Action("view.toggle_sidebar"), MenuSlot::Action("view.toggle_tab_bar"),
            MenuSlot::Action("view.toggle_toolbar"), MenuSlot::Action("view.toggle_status_bar"), MenuSlot::Separator,
            MenuSlot::Action("view.toggle_outline"), MenuSlot::Action("view.toggle_tags"),
            MenuSlot::Action("view.toggle_backlinks"), MenuSlot::Action("view.toggle_undo_tree"), MenuSlot::Separator,
            MenuSlot::Action("view.toggle_source_mode"), MenuSlot::Action("view.toggle_split_mode"),
            MenuSlot::Action("view.toggle_preview"),
            MenuSlot::Action("view.toggle_focus_mode"), MenuSlot::Action("view.toggle_typewriter"),
            MenuSlot::Action("view.toggle_zen_mode"), MenuSlot::Action("view.toggle_vim_mode"),
            MenuSlot::Separator, MenuSlot::Action("theme.cycle"),
        ],
    },
];

pub(crate) fn entry_for_id(id: &str) -> Option<&'static Entry> {
    COMMANDS
        .iter()
        .find(|e| e.id == id || e.aliases.contains(&id))
}

