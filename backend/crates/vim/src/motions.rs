//! Vim 移动指令（基于 `ropey::Rope` 字符偏移计算）。

use crate::types::Motion;
use ropey::Rope;

/// 移动结果区间（字符偏移）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionRange {
    pub from: usize,
    pub to: usize,
    pub inclusive: bool,
    pub linewise: bool,
}

/// 可选的视觉显示行查询接口，让 WYSIWYG 软折行下 `j`/`k`/`H`/`M`/`L` 仍按屏幕行移动。
pub trait VisualLineHelper {
    fn visual_up(&self, char_pos: usize, count: usize) -> Option<usize>;
    fn visual_down(&self, char_pos: usize, count: usize) -> Option<usize>;
    fn screen_anchor(&self, which: Motion) -> Option<usize>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharKind {
    Space,
    Word,
    Punct,
}

fn kind_of(ch: char) -> CharKind {
    if ch.is_whitespace() {
        CharKind::Space
    } else if ch.is_alphanumeric() || ch == '_' || ch > '\u{0080}' {
        CharKind::Word
    } else {
        CharKind::Punct
    }
}

fn line_bounds(rope: &Rope, char_pos: usize) -> (usize, usize) {
    let total = rope.len_chars();
    let pos = char_pos.min(total);
    let line = rope.char_to_line(pos);
    let start = rope.line_to_char(line);
    let mut end = rope.line_to_char((line + 1).min(rope.len_lines()));
    while end > start && matches!(rope.char(end - 1), '\n' | '\r') {
        end -= 1;
    }
    (start, end)
}

fn move_word_forward(rope: &Rope, mut pos: usize, count: usize, big: bool) -> usize {
    let total = rope.len_chars();
    for _ in 0..count {
        if pos >= total {
            break;
        }
        let ch = rope.char(pos);
        if big {
            if !ch.is_whitespace() {
                while pos < total && !rope.char(pos).is_whitespace() {
                    pos += 1;
                }
            }
        } else {
            let k = kind_of(ch);
            if k != CharKind::Space {
                while pos < total && kind_of(rope.char(pos)) == k {
                    pos += 1;
                }
            }
        }
        while pos < total && rope.char(pos).is_whitespace() {
            pos += 1;
        }
    }
    pos.min(total)
}

fn move_word_backward(rope: &Rope, mut pos: usize, count: usize, big: bool) -> usize {
    for _ in 0..count {
        if pos == 0 {
            break;
        }
        pos -= 1;
        while pos > 0 && rope.char(pos).is_whitespace() {
            pos -= 1;
        }
        if big {
            while pos > 0 && !rope.char(pos - 1).is_whitespace() {
                pos -= 1;
            }
        } else {
            let k = kind_of(rope.char(pos));
            while pos > 0 && kind_of(rope.char(pos - 1)) == k {
                pos -= 1;
            }
        }
    }
    pos
}

fn move_end_forward(rope: &Rope, mut pos: usize, count: usize, big: bool) -> usize {
    let total = rope.len_chars();
    for _ in 0..count {
        if pos + 1 >= total {
            pos = total.saturating_sub(1);
            break;
        }
        pos += 1;
        while pos < total && rope.char(pos).is_whitespace() {
            pos += 1;
        }
        if pos >= total {
            pos = total.saturating_sub(1);
            break;
        }
        if big {
            while pos + 1 < total && !rope.char(pos + 1).is_whitespace() {
                pos += 1;
            }
        } else {
            let k = kind_of(rope.char(pos));
            while pos + 1 < total && kind_of(rope.char(pos + 1)) == k {
                pos += 1;
            }
        }
    }
    pos.min(total)
}

fn find_char_in_line(
    rope: &Rope,
    pos: usize,
    target: char,
    count: usize,
    forward: bool,
    till: bool,
) -> Option<usize> {
    let (start, end) = line_bounds(rope, pos);
    let mut remaining = count.max(1);
    if forward {
        for idx in (pos + 1)..end {
            if rope.char(idx) == target {
                remaining -= 1;
                if remaining == 0 {
                    return Some(if till { idx.saturating_sub(1).max(pos) } else { idx });
                }
            }
        }
    } else {
        for idx in (start..pos).rev() {
            if rope.char(idx) == target {
                remaining -= 1;
                if remaining == 0 {
                    return Some(if till { (idx + 1).min(pos) } else { idx });
                }
            }
        }
    }
    None
}

fn match_bracket(rope: &Rope, pos: usize) -> Option<usize> {
    let total = rope.len_chars();
    if pos >= total {
        return None;
    }
    let ch = rope.char(pos);
    let (open, close, forward) = match ch {
        '(' => ('(', ')', true),
        '[' => ('[', ']', true),
        '{' => ('{', '}', true),
        '<' => ('<', '>', true),
        ')' => ('(', ')', false),
        ']' => ('[', ']', false),
        '}' => ('{', '}', false),
        '>' => ('<', '>', false),
        _ => return None,
    };
    let mut depth = 0usize;
    if forward {
        for idx in pos..total {
            let c = rope.char(idx);
            if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
        }
    } else {
        for idx in (0..=pos).rev() {
            let c = rope.char(idx);
            if c == close {
                depth += 1;
            } else if c == open {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
        }
    }
    None
}

/// 计算从 `head` 出发执行指定 `motion` 的目标位置与区间属性。
pub fn motion_range(
    rope: &Rope,
    head: usize,
    motion: Motion,
    count: usize,
    find_char: Option<char>,
    visual: Option<&dyn VisualLineHelper>,
) -> MotionRange {
    let total = rope.len_chars();
    let from = head.min(total);
    let count = count.max(1);
    let (lstart, lend) = line_bounds(rope, from);
    let mut inclusive = false;
    let mut linewise = false;

    let to = match motion {
        Motion::Left => from.saturating_sub(count).max(lstart),
        Motion::Right => (from + count).min(lend),
        Motion::Up => {
            linewise = true;
            if let Some(v) = visual.and_then(|h| h.visual_up(from, count)) {
                v
            } else {
                let col = from - lstart;
                let line = rope.char_to_line(from).saturating_sub(count);
                let (ns, ne) = line_bounds(rope, rope.line_to_char(line));
                (ns + col).min(ne)
            }
        }
        Motion::Down => {
            linewise = true;
            if let Some(v) = visual.and_then(|h| h.visual_down(from, count)) {
                v
            } else {
                let col = from - lstart;
                let max_line = rope.len_lines().saturating_sub(1);
                let line = (rope.char_to_line(from) + count).min(max_line);
                let (ns, ne) = line_bounds(rope, rope.line_to_char(line));
                (ns + col).min(ne)
            }
        }
        Motion::WordForward => move_word_forward(rope, from, count, false),
        Motion::BigWordForward => move_word_forward(rope, from, count, true),
        Motion::WordBackward => move_word_backward(rope, from, count, false),
        Motion::BigWordBackward => move_word_backward(rope, from, count, true),
        Motion::EndForward => {
            inclusive = true;
            move_end_forward(rope, from, count, false)
        }
        Motion::EndBackward => {
            inclusive = true;
            move_end_forward(rope, from, count, true)
        }
        Motion::LineStart => lstart,
        Motion::LineEnd => {
            inclusive = true;
            lend
        }
        Motion::FirstNonBlank => {
            let mut idx = lstart;
            while idx < lend && rope.char(idx).is_whitespace() {
                idx += 1;
            }
            idx
        }
        Motion::DocStart => {
            linewise = true;
            0
        }
        Motion::DocEnd => {
            linewise = true;
            total
        }
        Motion::FindChar => {
            inclusive = true;
            find_char
                .and_then(|c| find_char_in_line(rope, from, c, count, true, false))
                .unwrap_or(from)
        }
        Motion::ToChar => {
            inclusive = true;
            find_char
                .and_then(|c| find_char_in_line(rope, from, c, count, true, true))
                .unwrap_or(from)
        }
        Motion::FindCharBack => find_char
            .and_then(|c| find_char_in_line(rope, from, c, count, false, false))
            .unwrap_or(from),
        Motion::ToCharBack => find_char
            .and_then(|c| find_char_in_line(rope, from, c, count, false, true))
            .unwrap_or(from),
        Motion::ParagraphForward => {
            let mut line = rope.char_to_line(from);
            let max_line = rope.len_lines().saturating_sub(1);
            for _ in 0..count {
                while line < max_line && !rope.line(line).chars().all(|c| c.is_whitespace()) {
                    line += 1;
                }
                while line < max_line && rope.line(line).chars().all(|c| c.is_whitespace()) {
                    line += 1;
                }
            }
            rope.line_to_char(line)
        }
        Motion::ParagraphBackward => {
            let mut line = rope.char_to_line(from);
            for _ in 0..count {
                while line > 0 && rope.line(line).chars().all(|c| c.is_whitespace()) {
                    line -= 1;
                }
                while line > 0 && !rope.line(line - 1).chars().all(|c| c.is_whitespace()) {
                    line -= 1;
                }
            }
            rope.line_to_char(line)
        }
        Motion::SentenceForward => {
            let mut idx = from;
            for _ in 0..count {
                while idx < total && !matches!(rope.char(idx), '.' | '!' | '?') {
                    idx += 1;
                }
                if idx < total {
                    idx += 1;
                }
                while idx < total && rope.char(idx).is_whitespace() {
                    idx += 1;
                }
            }
            idx
        }
        Motion::SentenceBackward => {
            let mut idx = from.saturating_sub(1);
            for _ in 0..count {
                while idx > 0 && rope.char(idx).is_whitespace() {
                    idx -= 1;
                }
                while idx > 0 && !matches!(rope.char(idx - 1), '.' | '!' | '?') {
                    idx -= 1;
                }
            }
            idx
        }
        Motion::MatchingBracket => {
            inclusive = true;
            match_bracket(rope, from).unwrap_or(from)
        }
        Motion::ScreenTop => visual.and_then(|h| h.screen_anchor(Motion::ScreenTop)).unwrap_or(0),
        Motion::ScreenMiddle => visual
            .and_then(|h| h.screen_anchor(Motion::ScreenMiddle))
            .unwrap_or_else(|| rope.line_to_char(rope.len_lines() / 2)),
        Motion::ScreenBottom => visual
            .and_then(|h| h.screen_anchor(Motion::ScreenBottom))
            .unwrap_or(total),
    };

    MotionRange {
        from,
        to,
        inclusive,
        linewise,
    }
}
