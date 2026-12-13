//! 强类型应用命令注册表与模糊匹配命令面板目录（与原 `commandRegistry.ts` 全量对齐）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AppCommand {
    FileNew,
    FileOpen,
    FileOpenWorkspace,
    FileAddWorkspaceRoot,
    FileRemoveWorkspaceRoot,
    FileSetActiveWorkspaceRoot,
    FileSave,
    FileSaveAs,
    FileCloseTab,
    FileExportHtml,
    FileExportPdf,
    FileExportWord,
    FileExportPng,
    SearchWorkspaceAllRoots,
    EditUndo,
    EditRedo,
    EditFind,
    EditReplace,
    EditSelectSameWord,
    EditCopyAsMarkdown,
    EditCopyAsHtml,
    EditCopyAsPlain,
    EditSelectNextMatch,
    EditSelectAllMatches,
    EditUndoLastCursor,
    EditClearMultiCursor,
    EditAddColumnSelection,
    FormatSuperscript,
    FormatSubscript,
    BlockMoveUp,
    BlockMoveDown,
    ImageAlignLeft,
    ImageAlignCenter,
    ImageAlignRight,
    ImageAlignInline,
    ImageDelete,
    ViewToggleSidebar,
    ViewToggleOutline,
    ViewToggleTags,
    ViewToggleBacklinks,
    ViewToggleSourceMode,
    ViewToggleSplitMode,
    ViewTogglePreviewMode,
    ViewToggleFocusMode,
    ViewToggleZenMode,
    ViewToggleTypewriter,
    ViewToggleUndoTree,
    ViewToggleVimMode,
    UndoTreeGoToParent,
    UndoTreePruneCurrent,
    SearchWorkspace,
    SearchQuickSwitcher,
    ThemeCycle,
    ThemeLight,
    ThemeDark,
    ThemeOneDark,
    ThemeGraphite,
    ThemeUlysses,
    ThemeMaterialDark,
    ThemeBlueTopaz,
    LangEn,
    LangZh,
    LangJa,
    ToolsSpellcheck,
    ToolsBookmarks,
    ToolsSettings,
    InsertMermaid,
    InsertFrontmatter,
    InsertToc,
    InsertFootnoteRef,
    InsertFold,
    InsertSnippet,
}

#[derive(Debug, Clone)]
pub struct CommandDescriptor {
    pub cmd: AppCommand,
    pub id: &'static str,
    pub title_key: &'static str,
    pub fallback_title: &'static str,
    pub category_key: &'static str,
    pub keywords: &'static [&'static str],
}

pub const COMMAND_CATALOG: &[CommandDescriptor] = &[
    CommandDescriptor { cmd: AppCommand::FileNew, id: "file.new", title_key: "dialog.new_file", fallback_title: "New File", category_key: "menu.file", keywords: &["create", "document"] },
    CommandDescriptor { cmd: AppCommand::FileOpen, id: "file.open", title_key: "menu.open_file", fallback_title: "Open File", category_key: "menu.file", keywords: &["browse", "load"] },
    CommandDescriptor { cmd: AppCommand::FileOpenWorkspace, id: "file.open_workspace", title_key: "menu.open_workspace", fallback_title: "Open Folder", category_key: "menu.file", keywords: &["folder", "directory"] },
    CommandDescriptor { cmd: AppCommand::FileAddWorkspaceRoot, id: "file.add_workspace_root", title_key: "cmd.file.add_workspace_root", fallback_title: "Add Folder to Workspace", category_key: "menu.file", keywords: &["multi-root", "add"] },
    CommandDescriptor { cmd: AppCommand::FileRemoveWorkspaceRoot, id: "file.remove_workspace_root", title_key: "cmd.file.remove_workspace_root", fallback_title: "Remove Folder from Workspace", category_key: "menu.file", keywords: &["multi-root", "remove"] },
    CommandDescriptor { cmd: AppCommand::FileSetActiveWorkspaceRoot, id: "file.set_active_workspace_root", title_key: "cmd.file.set_active_workspace_root", fallback_title: "Switch Active Folder", category_key: "menu.file", keywords: &["multi-root", "switch"] },
    CommandDescriptor { cmd: AppCommand::FileSave, id: "file.save", title_key: "action.save", fallback_title: "Save", category_key: "menu.file", keywords: &["write", "persist"] },
    CommandDescriptor { cmd: AppCommand::FileSaveAs, id: "file.save_as", title_key: "cmd.file.save_as", fallback_title: "Save As", category_key: "menu.file", keywords: &["export", "rename"] },
    CommandDescriptor { cmd: AppCommand::FileCloseTab, id: "file.close_tab", title_key: "cmd.file.close_tab", fallback_title: "Close Tab", category_key: "menu.file", keywords: &["close"] },
    CommandDescriptor { cmd: AppCommand::FileExportHtml, id: "file.export_html", title_key: "menu.export_html", fallback_title: "Export HTML", category_key: "menu.file", keywords: &["html"] },
    CommandDescriptor { cmd: AppCommand::FileExportPdf, id: "file.export_pdf", title_key: "menu.export_pdf", fallback_title: "Export PDF", category_key: "menu.file", keywords: &["pdf"] },
    CommandDescriptor { cmd: AppCommand::FileExportWord, id: "file.export_word", title_key: "menu.export_word", fallback_title: "Export Word (.docx)", category_key: "menu.file", keywords: &["docx", "word"] },
    CommandDescriptor { cmd: AppCommand::FileExportPng, id: "file.export_png", title_key: "menu.export_png", fallback_title: "Export PNG Image", category_key: "menu.file", keywords: &["image", "png", "snapshot"] },
    CommandDescriptor { cmd: AppCommand::EditUndo, id: "edit.undo", title_key: "action.undo", fallback_title: "Undo", category_key: "menu.edit", keywords: &["revert"] },
    CommandDescriptor { cmd: AppCommand::EditRedo, id: "edit.redo", title_key: "action.redo", fallback_title: "Redo", category_key: "menu.edit", keywords: &["redo"] },
    CommandDescriptor { cmd: AppCommand::EditFind, id: "edit.find", title_key: "action.find", fallback_title: "Find", category_key: "menu.edit", keywords: &["search"] },
    CommandDescriptor { cmd: AppCommand::EditReplace, id: "edit.replace", title_key: "action.replace", fallback_title: "Find and Replace", category_key: "menu.edit", keywords: &["replace"] },
    CommandDescriptor { cmd: AppCommand::EditSelectSameWord, id: "edit.select_same_word", title_key: "cmd.edit.select_same_word", fallback_title: "Select Word", category_key: "menu.edit", keywords: &["word"] },
    CommandDescriptor { cmd: AppCommand::EditCopyAsMarkdown, id: "edit.copy_as_markdown", title_key: "cmd.edit.copy_as_markdown", fallback_title: "Copy as Markdown", category_key: "menu.edit", keywords: &["clipboard"] },
    CommandDescriptor { cmd: AppCommand::EditCopyAsHtml, id: "edit.copy_as_html", title_key: "cmd.edit.copy_as_html", fallback_title: "Copy as HTML", category_key: "menu.edit", keywords: &["clipboard", "rich"] },
    CommandDescriptor { cmd: AppCommand::EditCopyAsPlain, id: "edit.copy_as_plain", title_key: "cmd.edit.copy_as_plain", fallback_title: "Copy as Plain Text", category_key: "menu.edit", keywords: &["clipboard", "plain"] },
    CommandDescriptor { cmd: AppCommand::EditSelectNextMatch, id: "edit.select_next_match", title_key: "cmd.edit.select_next_match", fallback_title: "Select Next Match (Cmd+D)", category_key: "menu.edit", keywords: &["multicursor"] },
    CommandDescriptor { cmd: AppCommand::EditSelectAllMatches, id: "edit.select_all_matches", title_key: "cmd.edit.select_all_matches", fallback_title: "Select All Matches", category_key: "menu.edit", keywords: &["multicursor"] },
    CommandDescriptor { cmd: AppCommand::EditUndoLastCursor, id: "edit.undo_last_cursor", title_key: "cmd.edit.undo_last_cursor", fallback_title: "Undo Last Cursor", category_key: "menu.edit", keywords: &["multicursor"] },
    CommandDescriptor { cmd: AppCommand::EditClearMultiCursor, id: "edit.clear_multi_cursor", title_key: "cmd.edit.clear_multi_cursor", fallback_title: "Clear Multi-Cursor", category_key: "menu.edit", keywords: &["multicursor", "esc"] },
    CommandDescriptor { cmd: AppCommand::EditAddColumnSelection, id: "edit.add_column_selection", title_key: "cmd.edit.add_column_selection", fallback_title: "Column Selection", category_key: "menu.edit", keywords: &["column", "alt"] },
    CommandDescriptor { cmd: AppCommand::FormatSuperscript, id: "format.superscript", title_key: "toolbar.superscript", fallback_title: "Superscript", category_key: "cmd.category.format", keywords: &["sup"] },
    CommandDescriptor { cmd: AppCommand::FormatSubscript, id: "format.subscript", title_key: "toolbar.subscript", fallback_title: "Subscript", category_key: "cmd.category.format", keywords: &["sub"] },
    CommandDescriptor { cmd: AppCommand::BlockMoveUp, id: "block.move_up", title_key: "cmd.block.move_up", fallback_title: "Move Block Up", category_key: "cmd.category.block", keywords: &["reorder"] },
    CommandDescriptor { cmd: AppCommand::BlockMoveDown, id: "block.move_down", title_key: "cmd.block.move_down", fallback_title: "Move Block Down", category_key: "cmd.category.block", keywords: &["reorder"] },
    CommandDescriptor { cmd: AppCommand::ImageAlignLeft, id: "image.align_left", title_key: "cmd.image.align_left", fallback_title: "Align Image Left", category_key: "cmd.category.image", keywords: &["picture"] },
    CommandDescriptor { cmd: AppCommand::ImageAlignCenter, id: "image.align_center", title_key: "cmd.image.align_center", fallback_title: "Align Image Center", category_key: "cmd.category.image", keywords: &["picture"] },
    CommandDescriptor { cmd: AppCommand::ImageAlignRight, id: "image.align_right", title_key: "cmd.image.align_right", fallback_title: "Align Image Right", category_key: "cmd.category.image", keywords: &["picture"] },
    CommandDescriptor { cmd: AppCommand::ImageAlignInline, id: "image.align_inline", title_key: "cmd.image.align_inline", fallback_title: "Align Image Inline", category_key: "cmd.category.image", keywords: &["picture"] },
    CommandDescriptor { cmd: AppCommand::ImageDelete, id: "image.delete", title_key: "cmd.image.delete", fallback_title: "Delete Image", category_key: "cmd.category.image", keywords: &["picture"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleSidebar, id: "view.toggle_sidebar", title_key: "menu.toggle_sidebar", fallback_title: "Toggle Sidebar", category_key: "menu.view", keywords: &["sidebar"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleOutline, id: "view.toggle_outline", title_key: "toolbar.outline", fallback_title: "Toggle Outline", category_key: "menu.view", keywords: &["toc"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleTags, id: "view.toggle_tags", title_key: "toolbar.tags", fallback_title: "Toggle Tags", category_key: "menu.view", keywords: &["tags"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleBacklinks, id: "view.toggle_backlinks", title_key: "toolbar.backlinks", fallback_title: "Toggle Backlinks", category_key: "menu.view", keywords: &["backlinks"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleSourceMode, id: "view.toggle_source_mode", title_key: "toolbar.source_mode", fallback_title: "Toggle Source Mode", category_key: "menu.view", keywords: &["source"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleSplitMode, id: "view.toggle_split_mode", title_key: "view.split", fallback_title: "Toggle Split View", category_key: "menu.view", keywords: &["split", "preview"] },
    CommandDescriptor { cmd: AppCommand::ViewTogglePreviewMode, id: "view.toggle_preview", title_key: "menu.preview_mode", fallback_title: "Preview Mode", category_key: "menu.view", keywords: &["preview", "read", "reading"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleFocusMode, id: "view.toggle_focus_mode", title_key: "cmd.view.toggle_focus_mode", fallback_title: "Toggle Focus Mode", category_key: "menu.view", keywords: &["focus"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleZenMode, id: "view.toggle_zen_mode", title_key: "view.toggle_zen_mode", fallback_title: "Toggle Zen Mode", category_key: "menu.view", keywords: &["zen"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleTypewriter, id: "view.toggle_typewriter", title_key: "cmd.view.toggle_typewriter", fallback_title: "Toggle Typewriter Scroll", category_key: "menu.view", keywords: &["typewriter"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleUndoTree, id: "view.toggle_undo_tree", title_key: "cmd.view.toggle_undo_tree", fallback_title: "Toggle Undo Tree", category_key: "menu.view", keywords: &["undo", "tree"] },
    CommandDescriptor { cmd: AppCommand::ViewToggleVimMode, id: "view.toggle_vim_mode", title_key: "cmd.view.toggle_vim_mode", fallback_title: "Toggle Vim Mode", category_key: "menu.view", keywords: &["vim"] },
    CommandDescriptor { cmd: AppCommand::UndoTreeGoToParent, id: "undoTree.go_to_parent", title_key: "cmd.undoTree.go_to_parent", fallback_title: "Undo Tree: Go to Parent", category_key: "menu.view", keywords: &["undo", "parent"] },
    CommandDescriptor { cmd: AppCommand::UndoTreePruneCurrent, id: "undoTree.prune_current", title_key: "cmd.undoTree.prune_current", fallback_title: "Undo Tree: Prune Branch", category_key: "menu.view", keywords: &["undo", "prune"] },
    CommandDescriptor { cmd: AppCommand::SearchWorkspace, id: "search.workspace", title_key: "search.workspace_title", fallback_title: "Search in Workspace", category_key: "menu.search", keywords: &["workspace"] },
    CommandDescriptor { cmd: AppCommand::SearchWorkspaceAllRoots, id: "search.workspace_all_roots", title_key: "cmd.search.workspace_all_roots", fallback_title: "Search Across All Roots", category_key: "menu.search", keywords: &["all", "roots"] },
    CommandDescriptor { cmd: AppCommand::SearchQuickSwitcher, id: "search.quick_switcher", title_key: "empty.quick_switcher", fallback_title: "Quick Switcher", category_key: "menu.search", keywords: &["open", "jump"] },
    CommandDescriptor { cmd: AppCommand::ThemeCycle, id: "theme.cycle", title_key: "cmd.theme.cycle", fallback_title: "Cycle Theme", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeLight, id: "theme.light", title_key: "cmd.theme.light", fallback_title: "Theme: Cadmium Light", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeDark, id: "theme.dark", title_key: "cmd.theme.dark", fallback_title: "Theme: Dark", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeOneDark, id: "theme.one_dark", title_key: "cmd.theme.one_dark", fallback_title: "Theme: One Dark", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeGraphite, id: "theme.graphite", title_key: "cmd.theme.graphite", fallback_title: "Theme: Graphite", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeUlysses, id: "theme.ulysses", title_key: "cmd.theme.ulysses", fallback_title: "Theme: Ulysses", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeMaterialDark, id: "theme.material_dark", title_key: "cmd.theme.material_dark", fallback_title: "Theme: Material Dark", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::ThemeBlueTopaz, id: "theme.blue_topaz", title_key: "cmd.theme.blue_topaz", fallback_title: "Theme: Blue Topaz", category_key: "settings.theme", keywords: &["theme"] },
    CommandDescriptor { cmd: AppCommand::LangEn, id: "lang.en", title_key: "cmd.lang.en", fallback_title: "Language: English", category_key: "settings.language", keywords: &["english"] },
    CommandDescriptor { cmd: AppCommand::LangZh, id: "lang.zh", title_key: "cmd.lang.zh", fallback_title: "Language: 简体中文", category_key: "settings.language", keywords: &["chinese"] },
    CommandDescriptor { cmd: AppCommand::LangJa, id: "lang.ja", title_key: "cmd.lang.ja", fallback_title: "Language: 日本語", category_key: "settings.language", keywords: &["japanese"] },
    CommandDescriptor { cmd: AppCommand::ToolsSpellcheck, id: "tools.spellcheck", title_key: "cmd.tools.spellcheck", fallback_title: "Toggle Spellcheck", category_key: "cmd.category.tools", keywords: &["spell"] },
    CommandDescriptor { cmd: AppCommand::ToolsBookmarks, id: "tools.bookmarks", title_key: "cmd.tools.bookmarks", fallback_title: "Toggle Bookmarks", category_key: "cmd.category.tools", keywords: &["bookmark"] },
    CommandDescriptor { cmd: AppCommand::ToolsSettings, id: "tools.settings", title_key: "menu.settings", fallback_title: "Open Settings", category_key: "cmd.category.tools", keywords: &["preferences"] },
    CommandDescriptor { cmd: AppCommand::InsertMermaid, id: "insert.mermaid", title_key: "quick_insert.mermaid_title", fallback_title: "Insert Mermaid Diagram", category_key: "cmd.category.insert", keywords: &["diagram"] },
    CommandDescriptor { cmd: AppCommand::InsertFrontmatter, id: "insert.frontmatter", title_key: "cmd.insert.frontmatter", fallback_title: "Insert Frontmatter", category_key: "cmd.category.insert", keywords: &["yaml"] },
    CommandDescriptor { cmd: AppCommand::InsertToc, id: "insert.toc", title_key: "quick_insert.toc_title", fallback_title: "Insert Table of Contents", category_key: "cmd.category.insert", keywords: &["toc"] },
    CommandDescriptor { cmd: AppCommand::InsertFootnoteRef, id: "insert.footnote_ref", title_key: "quick_insert.footnote_ref_title", fallback_title: "Insert Footnote Reference", category_key: "cmd.category.insert", keywords: &["footnote"] },
    CommandDescriptor { cmd: AppCommand::InsertFold, id: "insert.fold", title_key: "cmd.insert.fold", fallback_title: "Insert Collapsible Section", category_key: "cmd.category.insert", keywords: &["details", "fold"] },
    CommandDescriptor { cmd: AppCommand::InsertSnippet, id: "insert.snippet", title_key: "cmd.insert.snippet", fallback_title: "Insert Snippet", category_key: "cmd.category.insert", keywords: &["template"] },
];

pub fn by_id(id: &str) -> Option<AppCommand> {
    COMMAND_CATALOG.iter().find(|d| d.id == id).map(|d| d.cmd)
}

pub fn search_commands<'a>(
    query: &str,
    translations: &HashMap<String, String>,
) -> Vec<(&'a CommandDescriptor, String)> {
    let q = query.trim().to_ascii_lowercase();
    COMMAND_CATALOG
        .iter()
        .filter_map(|d| {
            let title = translations
                .get(d.title_key)
                .cloned()
                .unwrap_or_else(|| d.fallback_title.to_string());
            if q.is_empty()
                || title.to_ascii_lowercase().contains(&q)
                || d.id.contains(&q)
                || d.keywords.iter().any(|k| k.contains(&q))
            {
                Some((d, title))
            } else {
                None
            }
        })
        .collect()
}
