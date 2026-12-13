//! 多光标选区管理：核心类型、单词边界与文本插入/删除。

pub mod multi;

use crate::document::Document;
use serde::{Deserialize, Serialize};

pub use multi::{
    ColumnLineSample, CursorHistory, MAX_CURSORS, Rect, add_cursor_checked,
    flatten_column_samples, normalize_cursors, normalize_rect,
};

/// 表示单个选区范围（位置均以字符索引计）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionRange {
    pub anchor: usize,
    pub head: usize,
    pub is_cursor: bool,
}

impl SelectionRange {
    pub fn new(anchor: usize, head: usize) -> Self {
        let is_cursor = anchor == head;
        Self {
            anchor,
            head,
            is_cursor,
        }
    }

    pub fn cursor(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
            is_cursor: true,
        }
    }

    pub fn from(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn to(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn len(&self) -> usize {
        if self.is_cursor {
            0
        } else {
            self.head.abs_diff(self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn contains(&self, pos: usize) -> bool {
        pos >= self.from() && pos <= self.to()
    }
}

/// 表示多个选区（多光标）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub ranges: Vec<SelectionRange>,
    pub primary_index: usize,
}

impl Selection {
    pub fn new() -> Self {
        Self {
            ranges: Vec::new(),
            primary_index: 0,
        }
    }

    pub fn single(pos: usize) -> Self {
        Self {
            ranges: vec![SelectionRange::cursor(pos)],
            primary_index: 0,
        }
    }

    pub fn add_cursor(&mut self, pos: usize) {
        if self.ranges.len() < MAX_CURSORS {
            self.ranges.push(SelectionRange::cursor(pos));
        }
    }

    pub fn add_range(&mut self, anchor: usize, head: usize) {
        if self.ranges.len() < MAX_CURSORS {
            self.ranges.push(SelectionRange::new(anchor, head));
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.ranges.len() {
            self.ranges.remove(index);
            if self.primary_index >= self.ranges.len() {
                self.primary_index = self.ranges.len().saturating_sub(1);
            }
        }
    }

    pub fn primary(&self) -> Option<&SelectionRange> {
        self.ranges.get(self.primary_index)
    }

    pub fn primary_position(&self) -> Option<usize> {
        self.primary().map(|r| r.head)
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// 每个光标都落在 `len` 个字符以内（撤销要恢复的旧选区先校验再用）。
    pub fn within(&self, len: usize) -> bool {
        self.primary_index < self.ranges.len() && self.ranges.iter().all(|r| r.anchor <= len && r.head <= len)
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn secondary_count(&self) -> usize {
        self.ranges.len().saturating_sub(1)
    }

    pub fn set_primary(&mut self, index: usize) {
        if index < self.ranges.len() {
            self.primary_index = index;
        }
    }

    pub fn clear(&mut self) {
        self.ranges.clear();
        self.primary_index = 0;
    }

    pub fn normalize(&mut self) {
        self.ranges.sort_by_key(|r| (r.from(), r.to()));
    }

    pub fn merge_overlapping(&mut self) {
        self.normalize();
        let ranges: Vec<SelectionRange> = std::mem::take(&mut self.ranges);
        let mut merged: Vec<SelectionRange> = Vec::new();
        for range in ranges {
            if let Some(last) = merged.last_mut()
                && range.from() <= last.to()
            {
                *last = SelectionRange::new(last.anchor, range.to().max(last.to()));
                continue;
            }
            merged.push(range);
        }
        self.ranges = merged;
        if self.primary_index >= self.ranges.len() {
            self.primary_index = self.ranges.len().saturating_sub(1);
        }
    }

    pub fn add_next_match(&mut self, doc: &Document, case_sensitive: bool, whole_word: bool) {
        let Some(primary) = self.primary().cloned() else {
            return;
        };
        if primary.is_cursor {
            self.select_word_at_cursor(doc);
            if self.primary().is_some_and(|r| !r.is_empty()) {
                return;
            }
        }
        let Some(primary) = self.primary() else {
            return;
        };
        let search_text = doc.text_normalized();
        let selected_text = char_substr(&search_text, primary.from(), primary.to());
        if selected_text.is_empty() {
            return;
        }
        let matches = doc.search(&selected_text, case_sensitive, whole_word, false);
        let after_pos = self.ranges.last().map_or(0, |r| r.to());
        if let Some((from, to)) = matches
            .iter()
            .copied()
            .find(|(f, t)| *f >= after_pos && !self.ranges.iter().any(|r| r.from() == *f && r.to() == *t))
            .or_else(|| {
                matches
                    .into_iter()
                    .find(|(f, t)| !self.ranges.iter().any(|r| r.from() == *f && r.to() == *t))
            })
        {
            self.add_range(from, to);
        }
    }

    pub fn add_all_matches(&mut self, doc: &Document, case_sensitive: bool, whole_word: bool) {
        if self.primary().is_some_and(|r| r.is_cursor) {
            self.select_word_at_cursor(doc);
        }
        let Some(primary) = self.primary() else {
            return;
        };
        let text = doc.text_normalized();
        let selected_text = if primary.is_cursor {
            get_word_at_position(&text, primary.head)
        } else {
            char_substr(&text, primary.from(), primary.to())
        };
        if selected_text.is_empty() {
            return;
        }
        for (from, to) in doc.search(&selected_text, case_sensitive, whole_word, false) {
            if self.ranges.len() >= MAX_CURSORS {
                break;
            }
            if !self.ranges.iter().any(|r| r.from() == from && r.to() == to) {
                self.add_range(from, to);
            }
        }
    }

    pub fn move_cursors(&mut self, offset: isize, extend: bool) {
        for (i, range) in self.ranges.iter_mut().enumerate() {
            let new_pos = (range.head as isize + offset).max(0) as usize;
            if extend {
                range.head = new_pos;
                range.is_cursor = range.anchor == range.head;
            } else if i == self.primary_index {
                range.head = new_pos;
                range.anchor = new_pos;
                range.is_cursor = true;
            }
        }
    }

    pub fn select_word_at_cursor(&mut self, doc: &Document) {
        let Some(pos) = self.primary_position() else {
            return;
        };
        let text = doc.text_normalized();
        let (from, to) = get_word_range(&text, pos);
        if let Some(range) = self.ranges.get_mut(self.primary_index) {
            range.anchor = from;
            range.head = to;
            range.is_cursor = from == to;
        }
    }
}

impl Default for Selection {
    fn default() -> Self {
        Self::new()
    }
}

pub fn get_word_at_position(text: &str, pos: usize) -> String {
    let (from, to) = get_word_range(text, pos);
    char_substr(text, from, to)
}

pub(crate) fn char_substr(text: &str, from: usize, to: usize) -> String {
    let n = text.chars().count();
    let to = to.min(n);
    let from = from.min(to);
    let byte_from = text.char_indices().nth(from).map_or(0, |(b, _)| b);
    let byte_to = text.char_indices().nth(to).map_or(text.len(), |(b, _)| b);
    text[byte_from..byte_to].to_string()
}

pub fn get_word_range(text: &str, pos: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if pos >= len {
        return (len, len);
    }
    let mut start = pos;
    let mut end = pos;
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    while end < len && is_word_char(chars[end]) {
        end += 1;
    }
    (start, end)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c > '\u{0080}'
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteDirection {
    Forward,
    Backward,
}

/// 在所有光标位置插入文本。
pub fn insert_at_selections(doc: &mut Document, selection: &Selection, text: &str) {
    let mut positions: Vec<usize> = selection.ranges.iter().map(|r| r.head).collect();
    positions.sort_unstable();
    positions.reverse();
    for pos in positions {
        doc.insert(pos, text);
    }
}

/// 在所有选区位置删除文本。
pub fn delete_at_selections(doc: &mut Document, selection: &mut Selection, direction: DeleteDirection) {
    selection.merge_overlapping();
    let mut ranges: Vec<(usize, usize)> = selection.ranges.iter().map(|r| (r.from(), r.to())).collect();
    ranges.sort_by_key(|r| r.0);
    ranges.reverse();

    let last_pos = match direction {
        DeleteDirection::Forward => ranges.first().map(|(f, _)| *f).unwrap_or(0),
        DeleteDirection::Backward => ranges.first().map(|(f, _)| f.saturating_sub(1)).unwrap_or(0),
    };

    for (from, to) in ranges {
        if to > from {
            doc.remove(from, to);
            continue;
        }
        match direction {
            DeleteDirection::Forward => {
                if to < doc.len_chars() {
                    doc.remove(to, (to + 1).min(doc.len_chars()));
                }
            }
            DeleteDirection::Backward => {
                if from > 0 {
                    doc.remove(from - 1, from);
                }
            }
        }
    }

    selection.ranges.clear();
    selection.ranges.push(SelectionRange::cursor(last_pos));
    selection.primary_index = 0;
}
