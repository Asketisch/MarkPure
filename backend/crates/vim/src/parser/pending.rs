//! 处于多键等待状态（Ex / FindChar / Replace / Operator / GPrefix 等）时的解析推进。

use super::{ParseResult, char_to_motion, char_to_text_object, is_escape, parse_ex_text, push_digit};
use crate::types::*;

pub(super) fn handle_ex_pending(state: &VimState, key: &VimKey, text: &str) -> ParseResult {
    let mut next = state.clone();
    match key {
        k if is_escape(k) => {
            next.pending = PendingBuffer::Idle;
            ParseResult::Pending(next)
        }
        VimKey::Special(SpecialKey::Enter) => {
            next.pending = PendingBuffer::Idle;
            match parse_ex_text(text) {
                Ok(cmd) => {
                    next.last_ex_error = None;
                    ParseResult::Ready {
                        state: next,
                        cmd: VimCommand::Ex(cmd),
                    }
                }
                Err(e) => {
                    next.last_ex_error = Some(e);
                    ParseResult::Pending(next)
                }
            }
        }
        VimKey::Special(SpecialKey::Backspace) => {
            let mut t = text.to_string();
            if t.pop().is_none() {
                next.pending = PendingBuffer::Idle;
            } else {
                next.pending = PendingBuffer::Ex { text: t };
            }
            ParseResult::Pending(next)
        }
        VimKey::Char(ch) => {
            let mut t = text.to_string();
            t.push(*ch);
            next.pending = PendingBuffer::Ex { text: t };
            ParseResult::Pending(next)
        }
        _ => ParseResult::Pending(next),
    }
}

pub(super) fn handle_operator_pending(
    state: &VimState,
    key: &VimKey,
    op: Operator,
    count: usize,
    post_count: Option<usize>,
) -> ParseResult {
    let mut next = state.clone();
    match key {
        VimKey::Char(c) if ('1'..='9').contains(c) || (*c == '0' && post_count.is_some()) => {
            let pc = push_digit(post_count.unwrap_or(0), *c);
            next.pending = PendingBuffer::Operator {
                op,
                count,
                post_count: Some(pc),
            };
            ParseResult::Pending(next)
        }
        VimKey::Char('d') if op == Operator::Delete => {
            next.pending = PendingBuffer::Idle;
            let total = count.saturating_mul(post_count.unwrap_or(1)).min(MAX_COUNT);
            ParseResult::Ready {
                state: next,
                cmd: VimCommand::OperatorLine { op, count: total },
            }
        }
        VimKey::Char('c') if op == Operator::Change => {
            next.pending = PendingBuffer::Idle;
            let total = count.saturating_mul(post_count.unwrap_or(1)).min(MAX_COUNT);
            ParseResult::Ready {
                state: next,
                cmd: VimCommand::OperatorLine { op, count: total },
            }
        }
        VimKey::Char('y') if op == Operator::Yank => {
            next.pending = PendingBuffer::Idle;
            let total = count.saturating_mul(post_count.unwrap_or(1)).min(MAX_COUNT);
            ParseResult::Ready {
                state: next,
                cmd: VimCommand::OperatorLine { op, count: total },
            }
        }
        VimKey::Char('i') if post_count.is_none() => {
            next.pending = PendingBuffer::OperatorObject {
                op,
                count,
                modifier: ObjectModifier::Inner,
            };
            ParseResult::Pending(next)
        }
        VimKey::Char('a') if post_count.is_none() => {
            next.pending = PendingBuffer::OperatorObject {
                op,
                count,
                modifier: ObjectModifier::Around,
            };
            ParseResult::Pending(next)
        }
        VimKey::Char('g') => {
            next.pending = PendingBuffer::GPrefix {
                count: Some(count.saturating_mul(post_count.unwrap_or(1)).min(MAX_COUNT)),
                op: Some(op),
            };
            ParseResult::Pending(next)
        }
        VimKey::Char(c @ ('f' | 'F' | 't' | 'T')) => {
            let motion = match c {
                'f' => Motion::FindChar,
                'F' => Motion::FindCharBack,
                't' => Motion::ToChar,
                _ => Motion::ToCharBack,
            };
            next.pending = PendingBuffer::FindChar {
                motion,
                count: count.saturating_mul(post_count.unwrap_or(1)).min(MAX_COUNT),
                op: Some(op),
            };
            ParseResult::Pending(next)
        }
        VimKey::Char(c) => {
            next.pending = PendingBuffer::Idle;
            if let Some(motion) = char_to_motion(*c) {
                let total = count.saturating_mul(post_count.unwrap_or(1)).min(MAX_COUNT);
                return ParseResult::Ready {
                    state: next,
                    cmd: VimCommand::OperatorMotion {
                        op,
                        count: total,
                        motion,
                        find_char: None,
                    },
                };
            }
            ParseResult::Pending(next)
        }
        _ => {
            next.pending = PendingBuffer::Idle;
            ParseResult::Pending(next)
        }
    }
}

pub(super) fn handle_short_pending(state: &VimState, key: &VimKey) -> Option<ParseResult> {
    let mut next = state.clone();
    match &state.pending {
        PendingBuffer::FindChar { motion, count, op } => {
            next.pending = PendingBuffer::Idle;
            if let VimKey::Char(ch) = key {
                let cmd = match op {
                    Some(op) => VimCommand::OperatorMotion {
                        op: *op,
                        count: *count,
                        motion: *motion,
                        find_char: Some(*ch),
                    },
                    None => VimCommand::Move {
                        motion: *motion,
                        count: *count,
                        find_char: Some(*ch),
                    },
                };
                return Some(ParseResult::Ready { state: next, cmd });
            }
            Some(ParseResult::Pending(next))
        }
        PendingBuffer::ReplaceChar { count } => {
            next.pending = PendingBuffer::Idle;
            if let VimKey::Char(ch) = key {
                return Some(ParseResult::Ready {
                    state: next,
                    cmd: VimCommand::ReplaceChar { ch: *ch, count: *count },
                });
            }
            Some(ParseResult::Pending(next))
        }
        PendingBuffer::GPrefix { count, op } => {
            next.pending = PendingBuffer::Idle;
            if matches!(key, VimKey::Char('g')) {
                let c = count.unwrap_or(1);
                let cmd = match op {
                    Some(op) => VimCommand::OperatorMotion {
                        op: *op,
                        count: c,
                        motion: Motion::DocStart,
                        find_char: None,
                    },
                    None => VimCommand::Move {
                        motion: Motion::DocStart,
                        count: c,
                        find_char: None,
                    },
                };
                return Some(ParseResult::Ready { state: next, cmd });
            }
            Some(ParseResult::Pending(next))
        }
        PendingBuffer::IndentPrefix { right, count } => {
            next.pending = PendingBuffer::Idle;
            let expected = if *right { '>' } else { '<' };
            if matches!(key, VimKey::Char(c) if *c == expected) {
                let op = if *right { Operator::Indent } else { Operator::Outdent };
                return Some(ParseResult::Ready {
                    state: next,
                    cmd: VimCommand::OperatorLine { op, count: *count },
                });
            }
            Some(ParseResult::Pending(next))
        }
        PendingBuffer::OperatorObject { op, count, modifier } => {
            next.pending = PendingBuffer::Idle;
            if let VimKey::Char(c) = key
                && let Some(obj) = char_to_text_object(*c)
            {
                return Some(ParseResult::Ready {
                    state: next,
                    cmd: VimCommand::OperatorTextObject {
                        op: *op,
                        count: *count,
                        obj,
                        modifier: *modifier,
                    },
                });
            }
            Some(ParseResult::Pending(next))
        }
        _ => None,
    }
}
