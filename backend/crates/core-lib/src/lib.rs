pub mod atomic;
pub mod config;
pub mod dirs;
pub mod document;
pub mod error;
pub mod i18n;
pub mod keymap;
pub mod markdown_lint;
pub mod selection;
pub mod tab;
pub mod theme;
pub mod undo_tree;
pub mod workspace;
pub mod workspace_root;

pub use config::{AppConfig, TextWidth};
pub use document::{Document, EditDelta, TextEdit};
pub use error::Error;
pub use keymap::{
    KeyBinding, default_keybindings, load_keybindings, reset_keybindings, save_keybindings,
    update_keybinding,
};
pub use markdown_lint::{LintReport, LintRule, lint_markdown};
pub use selection::{
    ColumnLineSample, CursorHistory, DeleteDirection, MAX_CURSORS, Selection, SelectionRange,
    add_cursor_checked, delete_at_selections, flatten_column_samples, get_word_at_position,
    get_word_range, insert_at_selections, normalize_cursors,
};
pub use tab::{TabState, WindowTabs, load_tabs, save_tabs, tabs_path};
pub use theme::{
    ResolvedTheme, RgbaColor, Theme, ThemeColors, ThemeId, apply_workspace_css_vars,
    builtin_theme, delete_custom_theme, export_theme_to_path, import_theme_from_path,
    load_custom_themes, save_custom_theme,
};
pub use undo_tree::{BranchNode, MAX_NODES_DEFAULT, THROTTLE_MS, UndoNodeSummary, UndoTree};
pub use workspace::{FolderInfo, Orientation, Pane, Workspace, WorkspaceState};
pub use workspace_root::WorkspaceRoot;
