//! Vim 文本对象区间求值（`iw`/`aw`/`i(`/`a(`/`i"`/`a"` 等）。

use crate::types::{ObjectModifier, TextObject};
use ropey::Rope;

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c > '\u{0080}'
}

fn find_word_object(rope: &Rope, pos: usize, modifier: ObjectModifier) -> Option<(usize, usize)> {
    let total = rope.len_chars();
    if total == 0 || pos >= total {
        return None;
    }
    let ch = rope.char(pos);
    let mut start = pos;
    let mut end = pos + 1;

    if ch.is_whitespace() {
        while start > 0 && rope.char(start - 1).is_whitespace() {
            start -= 1;
        }
        while end < total && rope.char(end).is_whitespace() {
            end += 1;
        }
    } else if is_word_char(ch) {
        while start > 0 && is_word_char(rope.char(start - 1)) {
            start -= 1;
        }
        while end < total && is_word_char(rope.char(end)) {
            end += 1;
        }
    } else {
        while start > 0 && !is_word_char(rope.char(start - 1)) && !rope.char(start - 1).is_whitespace() {
            start -= 1;
        }
        while end < total && !is_word_char(rope.char(end)) && !rope.char(end).is_whitespace() {
            end += 1;
        }
    }

    if modifier == ObjectModifier::Around {
        let prev_end = end;
        while end < total && rope.char(end).is_whitespace() && rope.char(end) != '\n' {
            end += 1;
        }
        if end == prev_end {
            while start > 0 && rope.char(start - 1).is_whitespace() && rope.char(start - 1) != '\n' {
                start -= 1;
            }
        }
    }
    Some((start, end))
}

fn find_paired(
    rope: &Rope,
    pos: usize,
    open: char,
    close: char,
    modifier: ObjectModifier,
) -> Option<(usize, usize)> {
    let total = rope.len_chars();
    if total == 0 || pos >= total {
        return None;
    }
    let mut depth = 0usize;
    let mut open_idx = None;
    for i in (0..=pos).rev() {
        let c = rope.char(i);
        if c == close && i != pos {
            depth += 1;
        } else if c == open {
            if depth == 0 {
                open_idx = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let start = open_idx?;
    let mut depth = 0usize;
    let mut close_idx = None;
    for i in (start + 1)..total {
        let c = rope.char(i);
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                close_idx = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let end = close_idx?;
    match modifier {
        ObjectModifier::Inner => Some((start + 1, end)),
        ObjectModifier::Around => Some((start, end + 1)),
    }
}

fn find_quote(
    rope: &Rope,
    pos: usize,
    quote: char,
    modifier: ObjectModifier,
) -> Option<(usize, usize)> {
    let line = rope.char_to_line(pos.min(rope.len_chars()));
    let lstart = rope.line_to_char(line);
    let lend = rope.line_to_char((line + 1).min(rope.len_lines()));
    let quotes: Vec<usize> = (lstart..lend).filter(|&i| rope.char(i) == quote).collect();
    for pair in quotes.as_chunks::<2>().0 {
        let (a, b) = (pair[0], pair[1]);
        if pos >= a && pos <= b {
            return match modifier {
                ObjectModifier::Inner => Some((a + 1, b)),
                ObjectModifier::Around => Some((a, b + 1)),
            };
        }
    }
    None
}

fn find_paragraph(rope: &Rope, pos: usize, modifier: ObjectModifier) -> Option<(usize, usize)> {
    let total_lines = rope.len_lines();
    if total_lines == 0 {
        return None;
    }
    let cur = rope.char_to_line(pos.min(rope.len_chars()));
    let is_blank = |l: usize| rope.line(l).chars().all(|c| c.is_whitespace());
    let mut start_line = cur;
    let mut end_line = cur;
    let blank = is_blank(cur);
    while start_line > 0 && is_blank(start_line - 1) == blank {
        start_line -= 1;
    }
    while end_line + 1 < total_lines && is_blank(end_line + 1) == blank {
        end_line += 1;
    }
    if modifier == ObjectModifier::Around {
        while end_line + 1 < total_lines && is_blank(end_line + 1) {
            end_line += 1;
        }
    }
    let start = rope.line_to_char(start_line);
    let end = rope.line_to_char((end_line + 1).min(total_lines));
    Some((start, end))
}

/// 返回文本对象对应的字符区间 `[from, to)`。
pub fn text_object_range(
    rope: &Rope,
    head: usize,
    obj: TextObject,
    modifier: ObjectModifier,
) -> Option<(usize, usize)> {
    let pos = head.min(rope.len_chars());
    match obj {
        TextObject::Word => find_word_object(rope, pos, modifier),
        TextObject::Paragraph => find_paragraph(rope, pos, modifier),
        TextObject::Sentence => {
            let total = rope.len_chars();
            let mut start = pos;
            while start > 0 && !matches!(rope.char(start - 1), '.' | '!' | '?') {
                start -= 1;
            }
            while start < total && rope.char(start).is_whitespace() {
                start += 1;
            }
            let mut end = pos;
            while end < total && !matches!(rope.char(end), '.' | '!' | '?') {
                end += 1;
            }
            if end < total {
                end += 1;
            }
            if modifier == ObjectModifier::Around {
                while end < total && rope.char(end).is_whitespace() {
                    end += 1;
                }
            }
            Some((start, end.max(start)))
        }
        TextObject::StringDouble => find_quote(rope, pos, '"', modifier),
        TextObject::StringSingle => find_quote(rope, pos, '\'', modifier),
        TextObject::StringTick => find_quote(rope, pos, '`', modifier),
        TextObject::Paren => find_paired(rope, pos, '(', ')', modifier),
        TextObject::Brace => find_paired(rope, pos, '{', '}', modifier),
        TextObject::Bracket => find_paired(rope, pos, '[', ']', modifier),
        TextObject::Angle => find_paired(rope, pos, '<', '>', modifier),
    }
}
