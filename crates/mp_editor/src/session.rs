//! 标签页编辑器会话状态与多标签页窗口管理器（连接 `Document`、`Selection`、`UndoTree`、`VimState`、`MarkdownDoc`）。

use fs::{read_file_sync, write_file_sync};
use markdown::ast::{LeafRange, MarkdownDoc, MdBlock, parse_document};
use markdown::reveal::reveal_leaf_block;
use mp_typeset::LiveBlockOverride;
use mp_vim::{ParseResult, VimKey, VimOutcome, VimState, execute_command, try_parse_command};
use mt_core::config::AppConfig;
use mt_core::markdown_lint::{LintReport, LintRule, lint_markdown};
use mt_core::selection::{CursorHistory, Selection};
use mt_core::tab::{TabState, WindowTabs, save_tabs};
use mt_core::undo_tree::{MAX_NODES_DEFAULT, UndoTree};
use mt_core::Document;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

pub type TabId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ViewMode {
    #[default]
    Wysiwyg,
    Source,
    Split,
    Preview,
}

/// 单个打开标签页的完整无头编辑会话。
#[derive(Debug, Clone)]
pub struct TabSession {
    pub id: TabId,
    pub workspace_root_id: Option<String>,
    pub document: Document,
    pub selection: Selection,
    pub cursor_history: CursorHistory,
    pub undo_tree: UndoTree,
    pub vim: VimState,
    pub parsed: MarkdownDoc,
    pub parsed_rev: u64,
    pub soft_breaks: bool,
    pub scroll_y: f32,
    pub split_ratio: f32,
    pub view_mode: ViewMode,
    pub read_only: bool,
    pub folded_headings: HashSet<usize>,
    pub external_conflict: bool,
    pub ime_preedit: Option<String>,
    pub last_edit_ms: u64,
}

impl TabSession {
    pub fn from_document(id: impl Into<String>, document: Document, soft_breaks: bool, ts_ms: u64) -> Self {
        let rev = document.revision();
        let parsed = parse_document(&document.text_normalized(), soft_breaks);
        let undo_tree = UndoTree::init(document.rope().clone(), Selection::single(0), ts_ms, MAX_NODES_DEFAULT);
        Self {
            id: id.into(),
            workspace_root_id: None,
            document,
            selection: Selection::single(0),
            cursor_history: CursorHistory::default(),
            undo_tree,
            vim: VimState::default(),
            parsed,
            parsed_rev: rev,
            soft_breaks,
            scroll_y: 0.0,
            split_ratio: 0.5,
            view_mode: ViewMode::Wysiwyg,
            read_only: false,
            folded_headings: HashSet::new(),
            external_conflict: false,
            ime_preedit: None,
            last_edit_ms: ts_ms,
        }
    }

    pub fn new_untitled(id: impl Into<String>, soft_breaks: bool, ts_ms: u64) -> Self {
        Self::from_document(id, Document::new(), soft_breaks, ts_ms)
    }

    pub fn open_path(id: impl Into<String>, path: &Path, soft_breaks: bool, ts_ms: u64) -> Result<Self, String> {
        let doc = read_file_sync(path).map_err(|e| e.to_string())?;
        Ok(Self::from_document(id, doc, soft_breaks, ts_ms))
    }

    /// 确保 `self.parsed` 与 `self.document` 版本同步。
    pub fn ensure_parsed(&mut self) -> &MarkdownDoc {
        if self.parsed_rev != self.document.revision() {
            self.parsed = parse_document(&self.document.text_normalized(), self.soft_breaks);
            self.parsed_rev = self.document.revision();
        }
        &self.parsed
    }

    /// 切换软换行渲染模式并强制重解析。旧实现只改配置不动 `parsed_rev`，
    /// 已开标签一直沿用旧解析，开关永远不生效。
    pub fn set_soft_breaks(&mut self, enabled: bool) {
        if self.soft_breaks == enabled {
            return;
        }
        self.soft_breaks = enabled;
        // revision 不变，把缓存版本号错开迫使下一次 `ensure_parsed` 重跑。
        self.parsed_rev = self.document.revision().wrapping_add(1);
    }

    /// 记录一次快照到分支撤销树（若文档与当前分支树节点相同或 1000ms 内连续输入则节流）。
    pub fn commit_snapshot(&mut self, ts_ms: u64) {
        self.last_edit_ms = ts_ms;
        self.undo_tree
            .append(self.document.rope().clone(), self.selection.clone(), ts_ms);
        self.ensure_parsed();
    }

    /// 一次用户输入开始时调用（按键、菜单命令、工具栏点击的入口处）：记下此刻的选区。
    /// 这次输入登记快照时选区随节点存下，撤销回到这一步之前，光标回到动手前的位置
    /// ——刚被格式化的那段文字重新选中，而不是上一次登记快照时的旧位置。
    pub fn note_selection_before_edit(&mut self) {
        self.undo_tree.note_selection_before_edit(self.selection.clone());
    }

    /// 非破坏性撤销到父节点。这一步动手前的选区还记着的话，光标回到那里。
    pub fn undo(&mut self) -> bool {
        let before = self.undo_tree.current_selection_before();
        let Some((rope, sel)) = self.undo_tree.go_to_parent() else {
            return false;
        };
        self.document.restore_rope(rope);
        self.selection = before.filter(|s| s.within(self.document.len_chars())).unwrap_or(sel);
        self.cursor_history.clear();
        self.ensure_parsed();
        true
    }

    /// 沿最近访问的子分支重做。
    pub fn redo(&mut self) -> bool {
        let child_id = self
            .undo_tree
            .nodes
            .get(&self.undo_tree.current_id)
            .and_then(|n| n.child_ids.last().cloned());
        let Some(cid) = child_id else {
            return false;
        };
        self.switch_undo_node(&cid)
    }

    pub fn switch_undo_node(&mut self, target_id: &str) -> bool {
        let Some((rope, sel)) = self.undo_tree.switch_to(target_id) else {
            return false;
        };
        self.document.restore_rope(rope);
        self.selection = sel;
        self.cursor_history.clear();
        self.ensure_parsed();
        true
    }

    /// 返回主光标当前所处的顶层叶子块信息（供光标邻近 Reveal 使用）。
    pub fn active_leaf(&mut self) -> Option<LeafRange> {
        let head_char = self.selection.primary_position().unwrap_or(0);
        let head_byte = self.document.char_to_byte(head_char);
        let doc = self.ensure_parsed();
        doc.leaves
            .iter()
            .find(|l| head_byte >= l.range.start && head_byte <= l.range.end)
            .cloned()
    }

    /// 构建供 `mp_typeset` 使用的局部即时语法展开覆写块。
    pub fn live_override_for_caret(&mut self) -> Option<LiveBlockOverride> {
        let head_char = self.selection.primary_position()?;
        let head_byte = self.document.char_to_byte(head_char);
        let preedit = self.ime_preedit.clone();
        let soft = self.soft_breaks;
        self.ensure_parsed();
        let bi = self
            .parsed
            .ranges
            .iter()
            .position(|r| head_byte >= r.start && head_byte <= r.end)?;
        let range = self.parsed.ranges.get(bi)?.clone();
        let text = self.document.text_normalized();
        let slice = text.get(range.clone())?;
        let rel_caret = head_byte.saturating_sub(range.start);

        let block = match self.parsed.blocks.get(bi) {
            Some(MdBlock::Paragraph(_) | MdBlock::Heading { .. }) => {
                let mut block = reveal_leaf_block(slice, Some(rel_caret), preedit.as_deref(), soft);
                // 揭示块是从块内切片单独解析出来的，锚点是块内相对偏移；换算回
                // 整篇文档的绝对字节，光标绘制、点击定位与 ↑/↓ 才认得它。
                // 回归：此前光标所在块的锚点全落在文首附近——按 ↓ 会跳回开头。
                match &mut block {
                    MdBlock::Paragraph(c) => c.source_base += range.start,
                    MdBlock::Heading { content, .. } => content.source_base += range.start,
                    _ => {}
                }
                block
            }
            Some(b @ (MdBlock::MathBlock { .. } | MdBlock::CodeBlock { is_mermaid: true, .. })) => {
                b.clone()
            }
            _ => return None,
        };
        Some(LiveBlockOverride { block_index: bi, block })
    }

    /// 把按键交由纯 Rust `mp_vim` 状态机处理；`vim.enabled` 为 `false` 时返回 `handled: false`。
    pub fn dispatch_vim_key(&mut self, key: VimKey, enabled: bool, ts_ms: u64) -> VimOutcome {
        self.vim.enabled = enabled;
        if !enabled {
            return VimOutcome::default();
        }
        match try_parse_command(&self.vim, &key) {
            ParseResult::Pending(next_state) => {
                self.vim = next_state;
                VimOutcome { handled: true, ..Default::default() }
            }
            ParseResult::Ready { state: next_state, cmd } => {
                self.vim = next_state;
                let out = execute_command(&self.vim, &self.document, &self.selection, &cmd, None);
                self.apply_vim_outcome(&out, ts_ms);
                out
            }
            ParseResult::Ignored => VimOutcome::default(),
        }
    }

    /// 对当前文档执行拼写检查（平台无关英文回退；macOS 上面板可路由至 `spellcheck::macos`）。
    pub fn check_spelling(&self, lang: &str) -> spellcheck::SpellCheckResult {
        spellcheck::check_spelling(&self.document.text_normalized(), lang)
    }

    fn apply_vim_outcome(&mut self, out: &VimOutcome, ts_ms: u64) {
        if out.trigger_undo {
            self.undo();
            return;
        }
        if out.trigger_redo {
            self.redo();
            return;
        }
        if !out.edits.is_empty() {
            self.document.apply_edits(&out.edits);
        }
        if let Some(sel) = &out.next_selection {
            self.selection = sel.clone();
        }
        if let Some(mode) = out.next_mode {
            self.vim.mode = mode;
        }
        if let Some(va) = out.visual_anchor {
            self.vim.visual_anchor = va;
        }
        if let Some(reg) = &out.register_update {
            self.vim.register = Some(reg.clone());
        }
        if !out.edits.is_empty() {
            self.commit_snapshot(ts_ms);
        }
    }

    /// 切换任务列表复选框 `[ ]` ↔ `[x]`。
    pub fn toggle_checkbox_at(&mut self, marker_byte: usize, ts_ms: u64) -> bool {
        let len = self.document.len_bytes();
        if marker_byte + 3 > len {
            return false;
        }
        let c0 = self.document.byte_to_char(marker_byte);
        let c1 = self.document.byte_to_char(marker_byte + 3);
        let cur = self.document.rope().slice(c0..c1).to_string();
        let next = match cur.as_str() {
            "[ ]" => "[x]",
            "[x]" | "[X]" => "[ ]",
            _ => return false,
        };
        self.document.replace(c0, c1, next);
        self.commit_snapshot(ts_ms);
        true
    }

    /// 保存到磁盘；当 `lint_on_save` 启用时先执行无损 Markdown 清理规则，并保持原编码与行尾。
    pub fn save(&mut self, cfg: &AppConfig, ts_ms: u64) -> Result<Option<LintReport>, String> {
        let path = self
            .document
            .path()
            .cloned()
            .ok_or_else(|| "cannot save untitled tab without a path".to_string())?;
        let mut report = None;
        if cfg.editor.lint_on_save {
            let cur = self.document.text_normalized();
            let rules = [
                LintRule::TrimTrailingWhitespace,
                LintRule::EnsureFinalNewline,
                LintRule::CollapseExcessBlankLines,
            ];
            let (cleaned, rep) = lint_markdown(&cur, &rules);
            if cleaned != cur {
                self.document.set_content(&cleaned);
                self.commit_snapshot(ts_ms);
            }
            report = Some(rep);
        }
        write_file_sync(&self.document, &path).map_err(|e| e.to_string())?;
        self.document.mark_saved();
        self.external_conflict = false;
        Ok(report)
    }

    pub fn save_as(&mut self, path: &Path, cfg: &AppConfig, ts_ms: u64) -> Result<Option<LintReport>, String> {
        self.document.set_path(path.to_path_buf());
        self.save(cfg, ts_ms)
    }

    /// 从磁盘重新加载（用于文件监听未脏自动刷新或冲突框点击「重载」）。
    pub fn reload_from_disk(&mut self, ts_ms: u64) -> Result<(), String> {
        let path = self
            .document
            .path()
            .cloned()
            .ok_or_else(|| "untitled tab has no disk file".to_string())?;
        let fresh = read_file_sync(&path).map_err(|e| e.to_string())?;
        let sel_pos = self
            .selection
            .primary_position()
            .unwrap_or(0)
            .min(fresh.len_chars());
        self.document = fresh;
        self.document.mark_saved();
        self.selection = Selection::single(sel_pos);
        self.external_conflict = false;
        self.commit_snapshot(ts_ms);
        Ok(())
    }

    pub fn to_tab_state(&self, total_height: f32) -> TabState {
        let ratio = if total_height > 1.0 {
            (self.scroll_y / total_height).clamp(0.0, 1.0) as f64
        } else {
            0.0
        };
        TabState {
            id: self.id.clone(),
            name: self.document.file_name().to_string(),
            path: self.document.path().map(|p| p.to_string_lossy().to_string()),
            content: String::new(),
            is_modified: self.document.is_dirty(),
            scroll_ratio: ratio,
            read_only: self.read_only,
            workspace_root_id: self.workspace_root_id.clone(),
        }
    }
}

/// 多标签页窗口管理器（支持打开去重、撕离新建独立窗口与持久化）。
#[derive(Debug, Default)]
pub struct EditorManager {
    pub tabs: Vec<TabSession>,
    pub active_tab_id: Option<TabId>,
    pub next_tab_seq: u64,
}

impl EditorManager {
    pub fn next_id(&mut self) -> TabId {
        self.next_tab_seq += 1;
        format!("tab-{}", self.next_tab_seq)
    }

    pub fn new_untitled(&mut self, soft_breaks: bool, ts_ms: u64) -> &mut TabSession {
        if let Some(id) = self.pristine_untitled() {
            self.active_tab_id = Some(id);
            return self.tabs.last_mut().unwrap();
        }
        let id = self.next_id();
        self.tabs.push(TabSession::new_untitled(id.clone(), soft_breaks, ts_ms));
        self.active_tab_id = Some(id);
        self.tabs.last_mut().unwrap()
    }

    /// 只剩一个「干净的空白未命名标签页」（刚启动、或刚关掉别的标签页）时返回它的
    /// id：新建标签页、打开文件都就地占用它。回归：启动时的空白「未命名」在打开
    /// 第一个文件之后还留在标签栏里；在它上面点「新建标签页」又多开一个空的。
    fn pristine_untitled(&self) -> Option<TabId> {
        match self.tabs.as_slice() {
            [only] if only.document.path().is_none() && only.document.is_empty() && !only.document.is_dirty() => {
                Some(only.id.clone())
            }
            _ => None,
        }
    }

    pub fn open_file(&mut self, path: &Path, root_id: Option<String>, soft_breaks: bool, ts_ms: u64) -> Result<&TabSession, String> {
        let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(pos) = self
            .tabs
            .iter()
            .position(|t| t.document.path().is_some_and(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()) == canon))
        {
            self.active_tab_id = Some(self.tabs[pos].id.clone());
            return Ok(&self.tabs[pos]);
        }
        let (id, slot) = match self.pristine_untitled() {
            Some(id) => (id, 0),
            None => (self.next_id(), self.tabs.len()),
        };
        let mut tab = TabSession::open_path(id.clone(), path, soft_breaks, ts_ms)?;
        tab.workspace_root_id = root_id;
        if slot < self.tabs.len() {
            self.tabs[slot] = tab;
        } else {
            self.tabs.push(tab);
        }
        self.active_tab_id = Some(id);
        Ok(&self.tabs[slot])
    }

    pub fn active_tab(&self) -> Option<&TabSession> {
        let id = self.active_tab_id.as_ref()?;
        self.tabs.iter().find(|t| &t.id == id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabSession> {
        let id = self.active_tab_id.clone()?;
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn activate(&mut self, id: &str) -> bool {
        if self.tabs.iter().any(|t| t.id == id) {
            self.active_tab_id = Some(id.to_string());
            true
        } else {
            false
        }
    }

    pub fn close_tab(&mut self, id: &str) -> Option<TabSession> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let removed = self.tabs.remove(idx);
        if self.active_tab_id.as_deref() == Some(id) {
            let next_idx = idx.min(self.tabs.len().saturating_sub(1));
            self.active_tab_id = self.tabs.get(next_idx).map(|t| t.id.clone());
        }
        Some(removed)
    }

    pub fn persist_window_tabs(&self, config_dir: &Path, window_id: &str) -> std::io::Result<()> {
        let win = WindowTabs {
            window_id: window_id.to_string(),
            active_tab_id: self.active_tab_id.clone(),
            tabs: self.tabs.iter().map(|t| t.to_tab_state(1000.0)).collect(),
        };
        save_tabs(config_dir, &[win])
    }
}
