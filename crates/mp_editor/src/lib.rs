//! `mp_editor`: MarkPure 纯 Rust 无头多标签编辑会话、快捷键、语法编辑原语与多根工作区服务。

pub mod autocomplete;
pub mod block_ops;
pub mod code_edit;
pub mod commands;
pub mod emoji;
pub mod links;
pub mod live_ops;
pub mod multi_cursor;
pub mod session;
pub mod table_cells;
#[cfg(test)]
mod tests;
pub mod workspace;

pub use autocomplete::{
    QUICK_INSERT_ITEMS, QuickInsertItem, Snippet, apply_quick_insert, complete_wikilink,
    expand_snippet_template, load_snippets, search_quick_insert, wikilink_candidates,
};
pub use block_ops::{
    BlockTemplate, MoveDir, apply_table_op, insert_block_template, insert_pasted_image, move_active_block,
    update_image_attrs,
};
pub use commands::{AppCommand, COMMAND_CATALOG, CommandDescriptor, by_id, search_commands};
pub use emoji::{DEFAULT_SHORTCODES, lookup_shortcode, match_trailing_shortcode};
pub use links::insert_link;
pub use live_ops::{
    LinePrefixKind, backspace, delete_forward, insert_inline_text, insert_text_with_options,
    smart_enter, smart_tab, toggle_heading, toggle_inline_wrap, toggle_line_prefix,
};
pub use multi_cursor::{
    apply_column_selection, clear_multi_cursor, copy_as_html, copy_as_markdown, copy_as_plain,
    demo_column_expand_down, secondary_cursor_count, select_all_matches, select_next_match,
    select_same_word, undo_last_cursor,
};
pub use session::{EditorManager, TabId, TabSession, ViewMode};
pub use table_cells::{TableCell, TableTool, apply_table_tool, table_cell_at};
pub use workspace::{BacklinkHit, TagOccurrence, WorkspaceHub};
