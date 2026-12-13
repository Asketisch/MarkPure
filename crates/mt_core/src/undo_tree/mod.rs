//! 分支式撤销树（P0-8）：支持非破坏性撤销分支切换、节点标记、折叠与 LRU 裁剪。

mod ops;
#[cfg(test)]
mod tests;

use crate::selection::Selection;
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 默认节点数硬上限（Rope 结构共享使 50 个分支的内存占用远低于 PM JSON）。
pub const MAX_NODES_DEFAULT: usize = 50;

/// 连续输入节流窗口（毫秒）：窗口内的连续编辑原地更新最新分支节点。
pub const THROTTLE_MS: u64 = 1000;

/// 撤销树中的单个文档快照节点。
#[derive(Debug, Clone)]
pub struct BranchNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub child_ids: Vec<String>,
    pub snapshot: Rope,
    pub selection: Selection,
    /// 这一步编辑动手之前的选区。
    /// 撤销回到父节点时光标回到这里：刚被格式化的那段文字重新选中。没有记录
    /// （非用户输入触发的改动）时为 `None`，撤销沿用父节点的选区。
    pub selection_before: Option<Selection>,
    pub custom_label: Option<String>,
    pub preview: String,
    pub timestamp_ms: u64,
    pub is_current: bool,
    pub collapsed: bool,
}

impl BranchNode {
    /// 用于面板展示的标签：优先自定义标签，否则取首行预览。
    pub fn display_label(&self) -> &str {
        self.custom_label.as_deref().unwrap_or(&self.preview)
    }
}

/// 面向 UI 展示的轻量只读摘要（不含 `Rope` 全文快照）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoNodeSummary {
    pub id: String,
    pub parent_id: Option<String>,
    pub child_ids: Vec<String>,
    pub label: String,
    pub timestamp_ms: u64,
    pub is_current: bool,
    pub collapsed: bool,
}

/// 完整的分支式撤销树状态。
#[derive(Debug, Clone)]
pub struct UndoTree {
    pub nodes: HashMap<String, BranchNode>,
    pub root_id: String,
    pub current_id: String,
    pub max_nodes: usize,
    pub next_id: u64,
    /// 用户输入开始时记下、还没随快照存进节点的选区（见 `note_selection_before_edit`）。
    pending_before: Option<Selection>,
}

impl Default for UndoTree {
    fn default() -> Self {
        Self::empty(MAX_NODES_DEFAULT)
    }
}

impl UndoTree {
    pub fn empty(max_nodes: usize) -> Self {
        Self {
            nodes: HashMap::new(),
            root_id: String::new(),
            current_id: String::new(),
            max_nodes: max_nodes.max(2),
            next_id: 1,
            pending_before: None,
        }
    }

    pub fn init(snapshot: Rope, selection: Selection, timestamp_ms: u64, max_nodes: usize) -> Self {
        let preview = node_text_preview(&snapshot, 32);
        let root = BranchNode {
            id: "b0".to_string(),
            parent_id: None,
            child_ids: Vec::new(),
            snapshot,
            selection,
            selection_before: None,
            custom_label: None,
            preview,
            timestamp_ms,
            is_current: true,
            collapsed: false,
        };
        let mut nodes = HashMap::new();
        nodes.insert("b0".to_string(), root);
        Self {
            nodes,
            root_id: "b0".to_string(),
            current_id: "b0".to_string(),
            max_nodes: max_nodes.max(2),
            next_id: 1,
            pending_before: None,
        }
    }

    pub fn current(&self) -> Option<&BranchNode> {
        self.nodes.get(&self.current_id)
    }

    pub fn node(&self, id: &str) -> Option<&BranchNode> {
        self.nodes.get(id)
    }

    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_forked(&self) -> bool {
        self.nodes.values().any(|n| n.child_ids.len() > 1)
    }

    pub fn branch_count(&self) -> usize {
        self.collect_leaves().len()
    }

    /// 导出 UI 渲染所需的拓扑摘要。
    pub fn summaries(&self) -> Vec<UndoNodeSummary> {
        let mut out: Vec<_> = self
            .nodes
            .values()
            .map(|n| UndoNodeSummary {
                id: n.id.clone(),
                parent_id: n.parent_id.clone(),
                child_ids: n.child_ids.clone(),
                label: n.display_label().to_string(),
                timestamp_ms: n.timestamp_ms,
                is_current: n.is_current,
                collapsed: n.collapsed,
            })
            .collect();
        out.sort_by(|a, b| a.timestamp_ms.cmp(&b.timestamp_ms).then_with(|| a.id.cmp(&b.id)));
        out
    }
}

/// 生成分支节点首行文本预览（截断到 `max_chars` + `…`）。
pub fn node_text_preview(rope: &Rope, max_chars: usize) -> String {
    let first_line = rope
        .lines()
        .find(|l| !l.chars().all(|c| c.is_whitespace()))
        .map(|l| l.to_string())
        .unwrap_or_default();
    let trimmed = first_line.trim();
    if trimmed.is_empty() {
        return "(empty)".to_string();
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(max_chars).collect();
        format!("{head}…")
    }
}
