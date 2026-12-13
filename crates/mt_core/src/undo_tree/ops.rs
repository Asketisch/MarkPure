//! 分支式撤销树的状态变更、树遍历与 LRU 裁剪逻辑。

use super::{BranchNode, THROTTLE_MS, UndoTree, node_text_preview};
use crate::selection::Selection;
use ropey::Rope;
use std::collections::HashSet;

impl UndoTree {
    /// 沿父链收集从根到 `tail_id` 的节点 id 集合。
    fn build_path(&self, tail_id: &str) -> HashSet<String> {
        let mut path = HashSet::new();
        let mut cur = Some(tail_id.to_string());
        while let Some(id) = cur {
            if !path.insert(id.clone()) {
                break;
            }
            cur = self.nodes.get(&id).and_then(|n| n.parent_id.clone());
        }
        path
    }

    fn refresh_current_flags(&mut self, tail_id: &str) {
        let path = self.build_path(tail_id);
        for (id, node) in &mut self.nodes {
            node.is_current = path.contains(id);
        }
    }

    /// 一次用户输入开始时记下当前选区：下一次 `append` 把它存进节点，撤销回到那一步
    /// 之前时光标回到动手前的位置。
    pub fn note_selection_before_edit(&mut self, selection: Selection) {
        self.pending_before = Some(selection);
    }

    /// 当前节点这一步编辑动手之前的选区（没记录过为 `None`）。
    pub fn current_selection_before(&self) -> Option<Selection> {
        self.nodes.get(&self.current_id).and_then(|n| n.selection_before.clone())
    }

    /// 追加一次编辑快照；遵循 1000ms 节流窗口（仅当 `current` 已有子节点时原地更新最新子节点）。
    pub fn append(&mut self, snapshot: Rope, selection: Selection, timestamp_ms: u64) -> String {
        let before = self.pending_before.take();
        if self.nodes.is_empty() {
            *self = Self::init(snapshot, selection, timestamp_ms, self.max_nodes);
            return self.current_id.clone();
        }
        let preview = node_text_preview(&snapshot, 32);
        let latest_child_id = self
            .nodes
            .get(&self.current_id)
            .and_then(|cur| cur.child_ids.last().cloned());

        if let Some(child_id) = latest_child_id
            && let Some(child) = self.nodes.get_mut(&child_id)
            && timestamp_ms.saturating_sub(child.timestamp_ms) <= THROTTLE_MS
            && child.child_ids.is_empty()
        {
            child.snapshot = snapshot;
            child.selection = selection;
            // 这个节点现在代表另一笔编辑（父节点仍是当前节点）：动手前的选区跟着换。
            // 这次没记录就留着原来的——它同样落在父节点的文档里。
            if before.is_some() {
                child.selection_before = before;
            }
            child.preview = preview;
            child.timestamp_ms = timestamp_ms;
            self.current_id = child_id.clone();
            self.refresh_current_flags(&child_id);
            return child_id;
        }

        let new_id = format!("b{}", self.next_id);
        self.next_id += 1;
        let parent_id = self.current_id.clone();
        let node = BranchNode {
            id: new_id.clone(),
            parent_id: Some(parent_id.clone()),
            child_ids: Vec::new(),
            snapshot,
            selection,
            selection_before: before,
            custom_label: None,
            preview,
            timestamp_ms,
            is_current: true,
            collapsed: false,
        };
        self.nodes.insert(new_id.clone(), node);
        if let Some(parent) = self.nodes.get_mut(&parent_id) {
            parent.child_ids.push(new_id.clone());
        }
        self.current_id = new_id.clone();
        self.refresh_current_flags(&new_id);
        self.gc_lru();
        new_id
    }

    /// 切换到任意历史节点，返回该节点冻结的 `(Rope, Selection)`。
    pub fn switch_to(&mut self, target_id: &str) -> Option<(Rope, Selection)> {
        if target_id == self.current_id || !self.nodes.contains_key(target_id) {
            return None;
        }
        self.current_id = target_id.to_string();
        self.refresh_current_flags(target_id);
        let node = self.nodes.get(target_id)?;
        Some((node.snapshot.clone(), node.selection.clone()))
    }

    /// 回到当前节点的父节点（若已是根则返回 `None`）。
    pub fn go_to_parent(&mut self) -> Option<(Rope, Selection)> {
        let parent_id = self.nodes.get(&self.current_id)?.parent_id.clone()?;
        self.switch_to(&parent_id)
    }

    /// 剪除指定节点及其整个子树（拒绝剪除根节点、当前节点或当前路径祖先）。
    pub fn prune(&mut self, id: &str) -> bool {
        if id == self.root_id || id == self.current_id || !self.nodes.contains_key(id) {
            return false;
        }
        if self.is_ancestor(id, &self.current_id) {
            return false;
        }
        let parent_id = self.nodes.get(id).and_then(|n| n.parent_id.clone());
        let to_remove = self.collect_subtree(id);
        for rem in to_remove {
            self.nodes.remove(&rem);
        }
        if let Some(pid) = parent_id
            && let Some(parent) = self.nodes.get_mut(&pid)
        {
            parent.child_ids.retain(|c| c != id);
        }
        true
    }

    pub fn set_label(&mut self, id: &str, label: impl Into<String>) -> bool {
        let Some(node) = self.nodes.get_mut(id) else {
            return false;
        };
        let text = label.into();
        node.custom_label = if text.trim().is_empty() { None } else { Some(text) };
        true
    }

    pub fn set_collapsed(&mut self, id: &str, collapsed: bool) -> bool {
        let Some(node) = self.nodes.get_mut(id) else {
            return false;
        };
        node.collapsed = collapsed;
        true
    }

    /// 超出 `max_nodes` 时优先裁剪时间戳最老的非当前叶子节点；绝不裁剪根节点或当前路径节点。
    pub fn gc_lru(&mut self) {
        while self.nodes.len() > self.max_nodes {
            let candidate = self
                .nodes
                .values()
                .filter(|n| {
                    n.id != self.root_id && !n.is_current && n.child_ids.is_empty()
                })
                .min_by_key(|n| (n.timestamp_ms, n.id.clone()))
                .map(|n| n.id.clone());
            let Some(victim) = candidate else {
                break;
            };
            if !self.prune(&victim) {
                break;
            }
        }
    }

    pub fn parent_of(&self, id: &str) -> Option<&BranchNode> {
        let pid = self.nodes.get(id)?.parent_id.as_deref()?;
        self.nodes.get(pid)
    }

    pub fn children_of(&self, id: &str) -> Vec<&BranchNode> {
        let Some(node) = self.nodes.get(id) else {
            return Vec::new();
        };
        node.child_ids
            .iter()
            .filter_map(|cid| self.nodes.get(cid))
            .collect()
    }

    pub fn is_ancestor(&self, ancestor_id: &str, node_id: &str) -> bool {
        let mut cur = Some(node_id.to_string());
        let mut seen = HashSet::new();
        while let Some(id) = cur {
            if id == ancestor_id {
                return true;
            }
            if !seen.insert(id.clone()) {
                break;
            }
            cur = self.nodes.get(&id).and_then(|n| n.parent_id.clone());
        }
        false
    }

    pub fn walk_to_root(&self, start_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(start_id.to_string());
        let mut seen = HashSet::new();
        while let Some(id) = cur {
            if !seen.insert(id.clone()) || !self.nodes.contains_key(&id) {
                break;
            }
            out.push(id.clone());
            cur = self.nodes.get(&id).and_then(|n| n.parent_id.clone());
        }
        out
    }

    pub fn find_lca(&self, a: &str, b: &str) -> Option<String> {
        let ancestors_a: HashSet<String> = self.walk_to_root(a).into_iter().collect();
        self.walk_to_root(b)
            .into_iter()
            .find(|id| ancestors_a.contains(id))
    }

    pub fn path_to(&self, target_id: &str) -> Vec<String> {
        let mut path = self.walk_to_root(target_id);
        path.reverse();
        path
    }

    pub fn collect_subtree(&self, root_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![root_id.to_string()];
        while let Some(id) = stack.pop() {
            if let Some(node) = self.nodes.get(&id) {
                out.push(id);
                for child in node.child_ids.iter().rev() {
                    stack.push(child.clone());
                }
            }
        }
        out
    }

    pub fn collect_leaves(&self) -> Vec<String> {
        self.nodes
            .values()
            .filter(|n| n.child_ids.is_empty())
            .map(|n| n.id.clone())
            .collect()
    }
}
