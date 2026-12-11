//! 多光标去重上限管理、矩形列选择展开与光标添加撤销栈。

use super::{Selection, SelectionRange};
use crate::document::{Document, TextEdit};

/// 多光标数量上限（与既有 P0-3 / P2-3 契约一致）。
pub const MAX_CURSORS: usize = 64;

/// 矩形几何区域（逻辑像素）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// 将任意方向拖出的起点/终点归一化为非负矩形。
pub fn normalise_rect(a: (f32, f32), b: (f32, f32)) -> Rect {
    Rect {
        left: a.0.min(b.0),
        top: a.1.min(b.1),
        right: a.0.max(b.0),
        bottom: a.1.max(b.1),
    }
}

pub fn normalize_rect(a: (f32, f32), b: (f32, f32)) -> Rect {
    normalise_rect(a, b)
}

/// 按起始位置排序、去重 `(anchor, head)` 并截断到 `MAX_CURSORS`。
pub fn normalize_cursors(mut cursors: Vec<SelectionRange>) -> Vec<SelectionRange> {
    cursors.sort_by_key(|c| (c.from(), c.to(), c.anchor, c.head));
    let mut deduped: Vec<SelectionRange> = Vec::with_capacity(cursors.len().min(MAX_CURSORS));
    for c in cursors {
        if deduped.iter().any(|d| d.anchor == c.anchor && d.head == c.head) {
            continue;
        }
        deduped.push(c);
        if deduped.len() >= MAX_CURSORS {
            break;
        }
    }
    deduped
}

/// 向光标列表添加一个光标/选区，拒绝重复并受 `MAX_CURSORS` 约束。
pub fn add_cursor_checked(
    list: &[SelectionRange],
    candidate: SelectionRange,
) -> (Vec<SelectionRange>, bool) {
    if list.len() >= MAX_CURSORS
        || list
            .iter()
            .any(|c| c.anchor == candidate.anchor && c.head == candidate.head)
    {
        return (list.to_vec(), false);
    }
    let mut next = list.to_vec();
    next.push(candidate);
    (normalize_cursors(next), true)
}

/// 列选择每行采样的逻辑结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnLineSample {
    pub left_char: usize,
    pub right_char: usize,
    pub inside_atomic_block: bool,
}

/// 将矩形列选择采样行展开为多选区：跳过代码块/表格等原子块，并在 `MAX_CURSORS` 处截断。
pub fn flatten_column_samples(samples: &[ColumnLineSample]) -> Vec<SelectionRange> {
    let mut out = Vec::new();
    for sample in samples {
        if sample.inside_atomic_block {
            continue;
        }
        let from = sample.left_char.min(sample.right_char);
        let to = sample.left_char.max(sample.right_char);
        out.push(SelectionRange::new(from, to));
        if out.len() >= MAX_CURSORS {
            break;
        }
    }
    normalize_cursors(out)
}

/// 记录光标追加快照，支持 `Cmd+U` 撤销上一次添加的光标/选区。
#[derive(Debug, Default, Clone)]
pub struct CursorHistory {
    snapshots: Vec<Selection>,
}

impl CursorHistory {
    pub fn push(&mut self, prev: Selection) {
        if self.snapshots.len() >= MAX_CURSORS {
            self.snapshots.remove(0);
        }
        self.snapshots.push(prev);
    }

    pub fn pop(&mut self) -> Option<Selection> {
        self.snapshots.pop()
    }

    pub fn clear(&mut self) {
        self.snapshots.clear();
    }
}

/// 在多光标/多选区上批量构造替换编辑，并返回编辑后的新选区位置。
pub fn fan_out_replace(
    doc: &mut Document,
    selection: &Selection,
    replacement: &str,
) -> Selection {
    let mut ranges: Vec<(usize, usize, usize)> = selection
        .ranges
        .iter()
        .enumerate()
        .map(|(idx, r)| (r.from(), r.to(), idx))
        .collect();
    ranges.sort_by_key(|r| (r.0, r.1));

    let edits: Vec<TextEdit> = ranges
        .iter()
        .map(|(from, to, _)| TextEdit::new(*from, *to, replacement))
        .collect();
    doc.apply_edits(&edits);

    let insert_chars = replacement.chars().count() as isize;
    let mut running_shift: isize = 0;
    let mut new_ranges = Vec::with_capacity(ranges.len());
    let mut new_primary = 0usize;

    for (from, to, orig_idx) in ranges {
        let start = (from as isize + running_shift).max(0) as usize;
        let end = (start as isize + insert_chars).max(0) as usize;
        if orig_idx == selection.primary_index {
            new_primary = new_ranges.len();
        }
        new_ranges.push(SelectionRange::cursor(end));
        let removed = (to - from) as isize;
        running_shift += insert_chars - removed;
    }

    Selection {
        ranges: new_ranges,
        primary_index: new_primary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Encoding;
    use crate::selection::{delete_at_selections, get_word_at_position, get_word_range, DeleteDirection};

    #[test]
    fn normalize_sorts_dedups_and_caps() {
        let out = normalize_cursors(vec![
            SelectionRange::cursor(10),
            SelectionRange::new(1, 2),
            SelectionRange::cursor(5),
            SelectionRange::new(7, 8),
            SelectionRange::cursor(5),
            SelectionRange::new(1, 2),
        ]);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], SelectionRange::new(1, 2));
        assert_eq!(out[1], SelectionRange::cursor(5));
        assert_eq!(out[2], SelectionRange::new(7, 8));
        assert_eq!(out[3], SelectionRange::cursor(10));

        let many: Vec<_> = (0..100).map(SelectionRange::cursor).collect();
        assert_eq!(normalize_cursors(many).len(), MAX_CURSORS);
    }

    #[test]
    fn add_cursor_checked_rejects_dup_and_cap() {
        let start = vec![SelectionRange::cursor(1)];
        let (same, changed) = add_cursor_checked(&start, SelectionRange::cursor(1));
        assert!(!changed);
        assert_eq!(same.len(), 1);

        let (fresh, changed) = add_cursor_checked(&start, SelectionRange::cursor(5));
        assert!(changed);
        assert_eq!(fresh, vec![SelectionRange::cursor(1), SelectionRange::cursor(5)]);

        let full: Vec<_> = (0..MAX_CURSORS).map(SelectionRange::cursor).collect();
        let (_, changed) = add_cursor_checked(&full, SelectionRange::cursor(200));
        assert!(!changed);
    }

    #[test]
    fn flatten_column_skips_atomic_and_caps() {
        let samples = vec![
            ColumnLineSample { left_char: 0, right_char: 4, inside_atomic_block: false },
            ColumnLineSample { left_char: 10, right_char: 14, inside_atomic_block: true },
            ColumnLineSample { left_char: 24, right_char: 20, inside_atomic_block: false },
        ];
        let out = flatten_column_samples(&samples);
        assert_eq!(out, vec![SelectionRange::new(0, 4), SelectionRange::new(20, 24)]);

        let many: Vec<_> = (0..120)
            .map(|i| ColumnLineSample {
                left_char: i * 10,
                right_char: i * 10 + 5,
                inside_atomic_block: false,
            })
            .collect();
        assert_eq!(flatten_column_samples(&many).len(), MAX_CURSORS);
    }

    #[test]
    fn fan_out_replace_updates_all_cursors_cleanly() {
        let mut doc = Document::from_content("foo bar foo baz", None, Encoding::Utf8);
        let sel = Selection {
            ranges: vec![SelectionRange::new(0, 3), SelectionRange::new(8, 11)],
            primary_index: 1,
        };
        let next = fan_out_replace(&mut doc, &sel, "quux");
        assert_eq!(doc.text_normalized(), "quux bar quux baz");
        assert_eq!(next.primary_index, 1);
        assert_eq!(next.ranges[0], SelectionRange::cursor(4));
        assert_eq!(next.ranges[1], SelectionRange::cursor(13));
    }

    #[test]
    fn word_range_and_delete_regressions() {
        assert_eq!(get_word_range("Hello world", 0), (0, 5));
        assert_eq!(get_word_at_position("你好 abc", 0), "你好");
        let mut doc = Document::from_content("abcde", None, Encoding::Utf8);
        let mut sel = Selection::single(3);
        delete_at_selections(&mut doc, &mut sel, DeleteDirection::Backward);
        assert_eq!(doc.text_normalized(), "abde");
        assert_eq!(sel.primary_position(), Some(2));
    }
}
