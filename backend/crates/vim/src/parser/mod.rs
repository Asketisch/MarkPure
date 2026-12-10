//! Vim 按键序列解析器入口。

pub mod ex;
mod pending;

use crate::types::*;
pub use ex::{parse_ex_text, serialize_pending};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseResult {
    Pending(VimState),
    Ready { state: VimState, cmd: VimCommand },
    Ignored,
}

pub(super) fn push_digit(current: usize, digit: char) -> usize {
    let d = digit.to_digit(10).unwrap_or(0) as usize;
    current.saturating_mul(10).saturating_add(d).min(MAX_COUNT)
}

pub(super) fn is_escape(key: &VimKey) -> bool {
    matches!(key, VimKey::Special(SpecialKey::Escape) | VimKey::Ctrl('c'))
}

pub(super) fn char_to_motion(c: char) -> Option<Motion> {
    match c {
        'h' => Some(Motion::Left),
        'j' => Some(Motion::Down),
        'k' => Some(Motion::Up),
        'l' => Some(Motion::Right),
        'w' => Some(Motion::WordForward),
        'b' => Some(Motion::WordBackward),
        'W' => Some(Motion::BigWordForward),
        'B' => Some(Motion::BigWordBackward),
        'e' => Some(Motion::EndForward),
        'E' => Some(Motion::EndBackward),
        '0' => Some(Motion::LineStart),
        '$' => Some(Motion::LineEnd),
        '^' => Some(Motion::FirstNonBlank),
        'G' => Some(Motion::DocEnd),
        '{' => Some(Motion::ParagraphBackward),
        '}' => Some(Motion::ParagraphForward),
        '(' => Some(Motion::SentenceBackward),
        ')' => Some(Motion::SentenceForward),
        '%' => Some(Motion::MatchingBracket),
        'H' => Some(Motion::ScreenTop),
        'M' => Some(Motion::ScreenMiddle),
        'L' => Some(Motion::ScreenBottom),
        _ => None,
    }
}

pub(super) fn char_to_text_object(c: char) -> Option<TextObject> {
    match c {
        'w' => Some(TextObject::Word),
        's' => Some(TextObject::Sentence),
        'p' => Some(TextObject::Paragraph),
        '"' => Some(TextObject::StringDouble),
        '\'' => Some(TextObject::StringSingle),
        '`' => Some(TextObject::StringTick),
        '(' | ')' | 'b' => Some(TextObject::Paren),
        '{' | '}' | 'B' => Some(TextObject::Brace),
        '[' | ']' => Some(TextObject::Bracket),
        '<' | '>' => Some(TextObject::Angle),
        _ => None,
    }
}

/// 消费一个按键并推进 Vim 状态机。
pub fn try_parse_command(state: &VimState, key: &VimKey) -> ParseResult {
    if !state.enabled || state.is_composing {
        return ParseResult::Ignored;
    }
    let mut next = state.clone();

    if matches!(state.mode, VimMode::Insert | VimMode::Replace) {
        if is_escape(key) {
            next.pending = PendingBuffer::Idle;
            return ParseResult::Ready {
                state: next,
                cmd: VimCommand::ExitToNormal,
            };
        }
        return ParseResult::Ignored;
    }

    if let PendingBuffer::Ex { text } = &state.pending {
        return pending::handle_ex_pending(state, key, text);
    }

    if is_escape(key) {
        next.pending = PendingBuffer::Idle;
        return if state.mode.is_visual() {
            ParseResult::Ready {
                state: next,
                cmd: VimCommand::ExitToNormal,
            }
        } else {
            ParseResult::Pending(next)
        };
    }

    if let Some(res) = pending::handle_short_pending(state, key) {
        return res;
    }

    if let PendingBuffer::Operator { op, count, post_count } = state.pending {
        return pending::handle_operator_pending(state, key, op, count, post_count);
    }

    let existing_count = match state.pending {
        PendingBuffer::Count(n) => Some(n),
        _ => None,
    };

    if let VimKey::Char(c) = key
        && (('1'..='9').contains(c) || (*c == '0' && existing_count.is_some()))
    {
        next.pending = PendingBuffer::Count(push_digit(existing_count.unwrap_or(0), *c));
        return ParseResult::Pending(next);
    }

    let count = existing_count.unwrap_or(1);
    next.pending = PendingBuffer::Idle;

    if state.mode.is_visual()
        && let Some(cmd) = match key {
            VimKey::Char('d') | VimKey::Char('x') => Some(VimCommand::VisualOperator { op: Operator::Delete }),
            VimKey::Char('c') => Some(VimCommand::VisualOperator { op: Operator::Change }),
            VimKey::Char('y') => Some(VimCommand::VisualOperator { op: Operator::Yank }),
            VimKey::Char('>') => Some(VimCommand::VisualOperator { op: Operator::Indent }),
            VimKey::Char('<') => Some(VimCommand::VisualOperator { op: Operator::Outdent }),
            VimKey::Char('I') if state.mode == VimMode::VisualBlock => Some(VimCommand::VisualInsert { append: false }),
            VimKey::Char('A') if state.mode == VimMode::VisualBlock => Some(VimCommand::VisualInsert { append: true }),
            _ => None,
        }
    {
        return ParseResult::Ready { state: next, cmd };
    }

    match key {
        VimKey::Ctrl('v') => ParseResult::Ready {
            state: next,
            cmd: VimCommand::EnterVisual { kind: VisualKind::Block },
        },
        VimKey::Ctrl('r') => ParseResult::Ready { state: next, cmd: VimCommand::Redo },
        VimKey::Special(SpecialKey::Left) => ParseResult::Ready {
            state: next,
            cmd: VimCommand::Move { motion: Motion::Left, count, find_char: None },
        },
        VimKey::Special(SpecialKey::Right) => ParseResult::Ready {
            state: next,
            cmd: VimCommand::Move { motion: Motion::Right, count, find_char: None },
        },
        VimKey::Special(SpecialKey::Up) => ParseResult::Ready {
            state: next,
            cmd: VimCommand::Move { motion: Motion::Up, count, find_char: None },
        },
        VimKey::Special(SpecialKey::Down) => ParseResult::Ready {
            state: next,
            cmd: VimCommand::Move { motion: Motion::Down, count, find_char: None },
        },
        VimKey::Special(SpecialKey::Home) => ParseResult::Ready {
            state: next,
            cmd: VimCommand::Move { motion: Motion::LineStart, count: 1, find_char: None },
        },
        VimKey::Special(SpecialKey::End) => ParseResult::Ready {
            state: next,
            cmd: VimCommand::Move { motion: Motion::LineEnd, count: 1, find_char: None },
        },
        VimKey::Char(':') => {
            next.pending = PendingBuffer::Ex { text: String::new() };
            ParseResult::Pending(next)
        }
        VimKey::Char('d') => {
            next.pending = PendingBuffer::Operator { op: Operator::Delete, count, post_count: None };
            ParseResult::Pending(next)
        }
        VimKey::Char('c') => {
            next.pending = PendingBuffer::Operator { op: Operator::Change, count, post_count: None };
            ParseResult::Pending(next)
        }
        VimKey::Char('y') => {
            next.pending = PendingBuffer::Operator { op: Operator::Yank, count, post_count: None };
            ParseResult::Pending(next)
        }
        VimKey::Char('>') => {
            next.pending = PendingBuffer::IndentPrefix { right: true, count };
            ParseResult::Pending(next)
        }
        VimKey::Char('<') => {
            next.pending = PendingBuffer::IndentPrefix { right: false, count };
            ParseResult::Pending(next)
        }
        VimKey::Char('g') => {
            next.pending = PendingBuffer::GPrefix { count: existing_count, op: None };
            ParseResult::Pending(next)
        }
        VimKey::Char(c @ ('f' | 'F' | 't' | 'T')) => {
            let motion = match c {
                'f' => Motion::FindChar,
                'F' => Motion::FindCharBack,
                't' => Motion::ToChar,
                _ => Motion::ToCharBack,
            };
            next.pending = PendingBuffer::FindChar { motion, count, op: None };
            ParseResult::Pending(next)
        }
        VimKey::Char('r') => {
            next.pending = PendingBuffer::ReplaceChar { count };
            ParseResult::Pending(next)
        }
        VimKey::Char('x') => ParseResult::Ready { state: next, cmd: VimCommand::DeleteChar { count, before: false } },
        VimKey::Char('X') => ParseResult::Ready { state: next, cmd: VimCommand::DeleteChar { count, before: true } },
        VimKey::Char('J') => ParseResult::Ready { state: next, cmd: VimCommand::JoinLines { count: count.max(2) } },
        VimKey::Char('p') => ParseResult::Ready { state: next, cmd: VimCommand::Paste { before: false, count } },
        VimKey::Char('P') => ParseResult::Ready { state: next, cmd: VimCommand::Paste { before: true, count } },
        VimKey::Char('u') => ParseResult::Ready { state: next, cmd: VimCommand::Undo },
        VimKey::Char('i') => ParseResult::Ready { state: next, cmd: VimCommand::EnterInsert { variant: InsertVariant::I } },
        VimKey::Char('I') => ParseResult::Ready { state: next, cmd: VimCommand::EnterInsert { variant: InsertVariant::BigI } },
        VimKey::Char('a') => ParseResult::Ready { state: next, cmd: VimCommand::EnterInsert { variant: InsertVariant::A } },
        VimKey::Char('A') => ParseResult::Ready { state: next, cmd: VimCommand::EnterInsert { variant: InsertVariant::BigA } },
        VimKey::Char('o') => ParseResult::Ready { state: next, cmd: VimCommand::EnterInsert { variant: InsertVariant::O } },
        VimKey::Char('O') => ParseResult::Ready { state: next, cmd: VimCommand::EnterInsert { variant: InsertVariant::BigO } },
        VimKey::Char('R') => ParseResult::Ready { state: next, cmd: VimCommand::EnterReplace },
        VimKey::Char('v') => ParseResult::Ready { state: next, cmd: VimCommand::EnterVisual { kind: VisualKind::Char } },
        VimKey::Char('V') => ParseResult::Ready { state: next, cmd: VimCommand::EnterVisual { kind: VisualKind::Line } },
        VimKey::Char(c) => {
            if let Some(motion) = char_to_motion(*c) {
                ParseResult::Ready {
                    state: next,
                    cmd: VimCommand::Move { motion, count, find_char: None },
                }
            } else {
                ParseResult::Pending(next)
            }
        }
        _ => ParseResult::Pending(next),
    }
}
