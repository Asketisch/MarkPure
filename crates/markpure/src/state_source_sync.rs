//! 源码编辑器与文档的同步：整份写回（切模式、切标签页）与分屏时的逐次编辑同步。

use crate::state::MarkPureWindow;
use gpui_kit::{App, Context, Focusable as _, Window};
use mp_editor::{TabSession, ViewMode};
use mt_core::selection::{Selection, SelectionRange};

/// 源码编辑器上一次同步到的 `(标签页, 文档修订号, 选区起点, 选区终点)`。
pub(crate) fn source_key(tab: &TabSession) -> (String, u64, usize, usize) {
    let (from, to) = tab.selection.primary().map(|r| (r.from(), r.to())).unwrap_or((0, 0));
    (tab.id.clone(), tab.document.revision(), from, to)
}

impl MarkPureWindow {
    /// 整份写回源码编辑器，文档的选区原样带过去。切标签页、切模式、撤销、工具栏格式化
    /// 之后都走这里：文档里选中哪段文字，源码区就该选中哪段。
    pub fn sync_source_editor_from_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.manager.active_tab() else { return };
        let txt = tab.document.text_normalized();
        let len = tab.document.len_chars();
        let mut picks: Vec<(std::ops::Range<usize>, bool)> = tab
            .selection
            .ranges
            .iter()
            .map(|r| {
                // 键盘往回选出来的选区锚点在右：区间要按从左到右给，方向另算。
                let (anchor, head) = (r.anchor.min(len), r.head.min(len));
                let (from, to) = (anchor.min(head), anchor.max(head));
                (tab.document.char_to_byte(from)..tab.document.char_to_byte(to), head < anchor)
            })
            .collect();
        if picks.is_empty() {
            picks.push((0..0, false));
        }
        self.source_synced = Some(source_key(tab));
        self.suppress_source_sync = true;
        self.source_editor.update(cx, |s, cx| {
            s.set_value(txt, window, cx);
            s.set_selections(picks, cx);
        });
        self.suppress_source_sync = false;
    }

    /// 源码区里的选区（含光标）→ 文档选区。只在源码区持有焦点时做：那时它是主导的
    /// 一侧，工具栏与命令要作用在源码里的光标处，而不是上一次在所见即所得里点的
    /// 位置。回归：在源码区选中一个词再点工具栏的「加粗」，加粗落在旧位置。
    ///
    /// 返回文档选区是否被更新。
    pub fn sync_selection_from_source(&mut self, window: &Window, cx: &App) -> bool {
        if !matches!(self.view_mode(), ViewMode::Source | ViewMode::Split) {
            return false;
        }
        let source = self.source_editor.read(cx);
        let focused = source.focus_handle(cx).is_focused(window);
        let picked = source.selections();
        if !focused {
            return false;
        }
        let Some(tab) = self.manager.active_tab_mut() else { return false };
        let len = tab.document.len_bytes();
        let at = |byte: usize| tab.document.byte_to_char(byte.min(len));
        let ranges: Vec<SelectionRange> = picked
            .iter()
            .map(|(range, reversed)| {
                let (from, to) = (at(range.start), at(range.end));
                if *reversed { SelectionRange::new(to, from) } else { SelectionRange::new(from, to) }
            })
            .collect();
        if ranges.is_empty() || (tab.selection.ranges == ranges && tab.selection.primary_index == 0) {
            return false;
        }
        tab.selection = Selection { ranges, primary_index: 0 };
        true
    }

    /// 分屏时让左半源码跟上文档：所见即所得一侧的每次编辑都写回源码编辑器，
    /// 源码里的光标跟着文档光标走（源码区不会每敲一键滚回顶部）。
    ///
    /// 按 `(标签页, 文档修订号, 选区)` 判断有没有落后：文本变了才整份写回，只有
    /// 光标挪了就只挪源码里的光标；源码一侧的编辑在订阅里登记，不会被原样写回、
    /// 打断源码里的光标。
    pub(crate) fn sync_split_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view_mode() != ViewMode::Split || self.suppress_source_sync {
            return;
        }
        // 源码区正持有焦点：它是主导的一侧，文档的光标跟着它走。
        if self.sync_selection_from_source(window, cx) {
            return;
        }
        let Some(tab) = self.manager.active_tab() else { return };
        let seen = source_key(tab);
        let prev = self.source_synced.as_ref();
        let text_changed = !prev.is_some_and(|k| k.0 == seen.0 && k.1 == seen.1);
        let caret_changed = !prev.is_some_and(|k| k.2 == seen.2 && k.3 == seen.3);
        if !text_changed && !caret_changed {
            return;
        }
        let caret = tab.document.char_to_byte(seen.3.min(tab.document.len_chars()));
        self.source_synced = Some(seen);
        self.suppress_source_sync = true;
        self.source_editor.update(cx, |s, cx| {
            if text_changed {
                s.set_value(tab.document.text_normalized(), window, cx);
            }
            if caret_changed {
                s.set_selections(vec![(caret..caret, false)], cx);
            }
        });
        self.suppress_source_sync = false;
    }
}
