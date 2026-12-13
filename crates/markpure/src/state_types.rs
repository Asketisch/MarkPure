//! 窗口状态枚举与公共辅助类型定义。

use gpui_kit::{Pixels, Point};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Outline,
    Tags,
    Backlinks,
    UndoTree,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Shortcuts,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerKind {
    LeftSidebar,
    RightInspector,
    SplitPane,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    CommandPalette,
    QuickSwitcher,
    Settings,
    Snippets,
    LinkPrompt,
    ImagePrompt,
    UnsavedClose(String),
    ExternalConflict(String),
    DiagramZoom(String),
    NewFilePrompt,
    NewFolderPrompt(String),
    RenameFilePrompt(String),
}

#[derive(Debug, Clone)]
pub enum EditorPopup {
    QuickInsert { trigger_char: usize, query: String },
    WikiLink { trigger_char: usize, query: String },
    ContextMenu(Point<Pixels>),
    TabContextMenu { tab_id: String, pos: Point<Pixels> },
    FileContextMenu { path: String, is_dir: bool, root_id: String, pos: Point<Pixels> },
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
