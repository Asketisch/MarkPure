//! 多光标（Cmd+D / Cmd+Shift+L / Cmd+U / Escape）、Alt+Drag 列选择与多格式复制。

use crate::session::TabSession;
use mt_core::selection::{ColumnLineSample, MAX_CURSORS, SelectionRange, flatten_column_samples};

/// `Cmd+D`: 选中下一个同词出现并压入光标撤销历史。
pub fn select_next_match(tab: &mut TabSession) {
    let prev = tab.selection.clone();
    tab.selection.add_next_match(&tab.document, false, false);
    if tab.selection != prev {
        tab.cursor_history.push(prev);
    }
}

/// `Cmd+Shift+L`: 选中文档中全部匹配（受 `MAX_CURSORS = 64` 限制）。
pub fn select_all_matches(tab: &mut TabSession) {
    let prev = tab.selection.clone();
    tab.selection.add_all_matches(&tab.document, false, false);
    if tab.selection != prev {
        tab.cursor_history.push(prev);
    }
}

/// `Cmd+U`: 撤销最近一次多光标添加。
pub fn undo_last_cursor(tab: &mut TabSession) -> bool {
    if let Some(prev) = tab.cursor_history.pop() {
        tab.selection = prev;
        true
    } else {
        false
    }
}

/// `Escape`: 清除所有副光标并重置光标撤销历史。
pub fn clear_multi_cursor(tab: &mut TabSession) {
    let primary = tab
        .selection
        .primary()
        .cloned()
        .unwrap_or_else(|| SelectionRange::cursor(0));
    tab.selection.ranges = vec![primary];
    tab.selection.primary_index = 0;
    tab.cursor_history.clear();
}

/// 选中当前主光标所在的整个单词。
pub fn select_same_word(tab: &mut TabSession) {
    tab.cursor_history.push(tab.selection.clone());
    tab.selection.select_word_at_cursor(&tab.document);
}

/// 从矩形列选择采样行设置多选区（跳过代码块/表格原子块，最多 `MAX_CURSORS` 个）。
pub fn apply_column_selection(tab: &mut TabSession, samples: &[ColumnLineSample]) {
    let flattened = flatten_column_samples(samples);
    if !flattened.is_empty() {
        tab.cursor_history.push(tab.selection.clone());
        tab.selection.ranges = flattened;
        tab.selection.primary_index = 0;
    }
}

/// 命令面板中的演示入口：从当前主光标向下 3 行生成列选光标。
pub fn demo_column_expand_down(tab: &mut TabSession) {
    let head = tab.selection.primary_position().unwrap_or(0);
    let line = tab.document.char_to_line(head);
    let line_start = tab.document.line_to_char(line);
    let col = head.saturating_sub(line_start);
    let mut samples = Vec::new();
    for l in line..(line + 4).min(tab.document.len_lines()) {
        let ls = tab.document.line_to_char(l);
        let llen = tab.document.line_text(l).chars().count();
        let pos = ls + col.min(llen);
        samples.push(ColumnLineSample {
            left_char: pos,
            right_char: pos,
            inside_atomic_block: false,
        });
    }
    apply_column_selection(tab, &samples);
}

/// 提取选中范围或全文的 Markdown 文本（多光标时按行拼接）。
pub fn copy_as_markdown(tab: &TabSession) -> String {
    let selected: Vec<String> = tab
        .selection
        .ranges
        .iter()
        .filter(|r| !r.is_empty())
        .map(|r| {
            let from = r.from().min(tab.document.len_chars());
            let to = r.to().min(tab.document.len_chars());
            tab.document.rope().slice(from..to).to_string()
        })
        .collect();
    if !selected.is_empty() {
        selected.join("\n")
    } else {
        tab.document.text_normalized()
    }
}

/// 提取选中范围或全文的渲染 HTML。
pub fn copy_as_html(tab: &TabSession) -> String {
    let md = copy_as_markdown(tab);
    markdown::to_html(&md)
}

/// 提取纯文本（剥离常见 Markdown 语法符号，用于 `copy_as_plain`）。
pub fn copy_as_plain(tab: &TabSession) -> String {
    let md = copy_as_markdown(tab);
    let mut out = Vec::new();
    for line in md.lines() {
        let s = line
            .trim_start_matches(['#', '>', ' ', '\t'])
            .replace("**", "")
            .replace("~~", "")
            .replace("==", "")
            .replace('`', "");
        out.push(s);
    }
    out.join("\n")
}

pub fn secondary_cursor_count(tab: &TabSession) -> usize {
    tab.selection.ranges.len().saturating_sub(1).min(MAX_CURSORS)
}
