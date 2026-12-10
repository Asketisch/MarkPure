//! Vim 命令求值器：输出编辑事务、模式切换、寄存器与多光标目标，不直接持有 UI。

use crate::motions::{VisualLineHelper, motion_range};
use crate::objects::text_object_range;
use crate::types::*;
use mt_core::document::{Document, TextEdit};
use mt_core::selection::{Selection, SelectionRange};

#[derive(Debug, Clone, Default)]
pub struct VimOutcome {
    pub edits: Vec<TextEdit>,
    pub next_selection: Option<Selection>,
    pub next_mode: Option<VimMode>,
    pub visual_anchor: Option<Option<usize>>,
    pub register_update: Option<Register>,
    pub trigger_undo: bool,
    pub trigger_redo: bool,
    pub ex_cmd: Option<ExCmd>,
    pub handled: bool,
}

fn line_char_range(doc: &Document, line: usize) -> (usize, usize) {
    let total_lines = doc.len_lines();
    let start = doc.line_to_char(line.min(total_lines));
    let end = doc.line_to_char((line + 1).min(total_lines));
    (start, end)
}

fn indent_lines_edits(doc: &Document, first_line: usize, last_line: usize, right: bool) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    for line in first_line..=last_line.min(doc.len_lines().saturating_sub(1)) {
        let start = doc.line_to_char(line);
        if right {
            edits.push(TextEdit::new(start, start, "  "));
        } else {
            let text = doc.line_text(line);
            let remove_len = if text.starts_with("  ") {
                2
            } else if text.starts_with('\t') || text.starts_with(' ') {
                1
            } else {
                0
            };
            if remove_len > 0 {
                edits.push(TextEdit::new(start, start + remove_len, ""));
            }
        }
    }
    edits
}

fn apply_op_on_range(
    doc: &Document,
    op: Operator,
    from: usize,
    to: usize,
    linewise: bool,
) -> VimOutcome {
    let from = from.min(doc.len_chars());
    let to = to.min(doc.len_chars()).max(from);
    let mut out = VimOutcome {
        handled: true,
        ..Default::default()
    };
    let slice_text = doc.rope().slice(from..to).to_string();

    match op {
        Operator::Yank => {
            out.register_update = Some(Register {
                text: slice_text,
                linewise,
            });
            out.next_selection = Some(Selection::single(from));
            out.next_mode = Some(VimMode::Normal);
            out.visual_anchor = Some(None);
        }
        Operator::Delete => {
            out.register_update = Some(Register {
                text: slice_text,
                linewise,
            });
            out.edits.push(TextEdit::new(from, to, ""));
            out.next_selection = Some(Selection::single(from));
            out.next_mode = Some(VimMode::Normal);
            out.visual_anchor = Some(None);
        }
        Operator::Change => {
            out.register_update = Some(Register {
                text: slice_text,
                linewise,
            });
            out.edits.push(TextEdit::new(from, to, ""));
            out.next_selection = Some(Selection::single(from));
            out.next_mode = Some(VimMode::Insert);
            out.visual_anchor = Some(None);
        }
        Operator::Indent | Operator::Outdent => {
            let l1 = doc.char_to_line(from);
            let l2 = doc.char_to_line(to.saturating_sub(1).max(from));
            out.edits = indent_lines_edits(doc, l1, l2, op == Operator::Indent);
            out.next_selection = Some(Selection::single(doc.line_to_char(l1)));
            out.next_mode = Some(VimMode::Normal);
            out.visual_anchor = Some(None);
        }
    }
    out
}

/// 根据当前状态、文档和选区计算命令结果（不直接改写 `doc`，交由上层提交 Undo 事务）。
pub fn execute_command(
    state: &VimState,
    doc: &Document,
    selection: &Selection,
    cmd: &VimCommand,
    visual_helper: Option<&dyn VisualLineHelper>,
) -> VimOutcome {
    let head = selection.primary_position().unwrap_or(0).min(doc.len_chars());
    let mut out = VimOutcome {
        handled: true,
        ..Default::default()
    };

    match cmd {
        VimCommand::Undo => {
            out.trigger_undo = true;
            out
        }
        VimCommand::Redo => {
            out.trigger_redo = true;
            out
        }
        VimCommand::Ex(ex) => {
            out.ex_cmd = Some(ex.clone());
            out
        }
        VimCommand::ExitToNormal => {
            out.next_mode = Some(VimMode::Normal);
            out.visual_anchor = Some(None);
            out.next_selection = Some(Selection::single(head));
            out
        }
        VimCommand::EnterReplace => {
            out.next_mode = Some(VimMode::Replace);
            out
        }
        VimCommand::EnterVisual { kind } => {
            let mode = match kind {
                VisualKind::Char => VimMode::Visual,
                VisualKind::Line => VimMode::VisualLine,
                VisualKind::Block => VimMode::VisualBlock,
            };
            out.next_mode = Some(mode);
            out.visual_anchor = Some(Some(head));
            if *kind == VisualKind::Line {
                let line = doc.char_to_line(head);
                let (ls, le) = line_char_range(doc, line);
                out.next_selection = Some(Selection {
                    ranges: vec![SelectionRange::new(ls, le)],
                    primary_index: 0,
                });
            }
            out
        }
        VimCommand::EnterInsert { variant } => {
            out.next_mode = Some(VimMode::Insert);
            out.visual_anchor = Some(None);
            let line = doc.char_to_line(head);
            let lstart = doc.line_to_char(line);
            let line_len = doc.line_text(line).chars().count();
            let lend = lstart + line_len;
            match variant {
                InsertVariant::I => out.next_selection = Some(Selection::single(head)),
                InsertVariant::BigI => {
                    let mut p = lstart;
                    while p < lend && doc.rope().char(p).is_whitespace() {
                        p += 1;
                    }
                    out.next_selection = Some(Selection::single(p));
                }
                InsertVariant::A => {
                    out.next_selection = Some(Selection::single((head + 1).min(lend)));
                }
                InsertVariant::BigA => {
                    out.next_selection = Some(Selection::single(lend));
                }
                InsertVariant::O => {
                    out.edits.push(TextEdit::new(lend, lend, "\n"));
                    out.next_selection = Some(Selection::single(lend + 1));
                }
                InsertVariant::BigO => {
                    out.edits.push(TextEdit::new(lstart, lstart, "\n"));
                    out.next_selection = Some(Selection::single(lstart));
                }
            }
            out
        }
        VimCommand::Move {
            motion,
            count,
            find_char,
        } => {
            let mr = motion_range(doc.rope(), head, *motion, *count, *find_char, visual_helper);
            if state.mode.is_visual() {
                let anchor = state.visual_anchor.unwrap_or(head);
                let sel = if state.mode == VimMode::VisualLine {
                    let l1 = doc.char_to_line(anchor.min(mr.to));
                    let l2 = doc.char_to_line(anchor.max(mr.to));
                    let (s, _) = line_char_range(doc, l1);
                    let (_, e) = line_char_range(doc, l2);
                    Selection {
                        ranges: vec![SelectionRange::new(s, e)],
                        primary_index: 0,
                    }
                } else {
                    Selection {
                        ranges: vec![SelectionRange::new(anchor, mr.to)],
                        primary_index: 0,
                    }
                };
                out.next_selection = Some(sel);
            } else {
                out.next_selection = Some(Selection::single(mr.to));
            }
            out
        }
        VimCommand::OperatorMotion {
            op,
            count,
            motion,
            find_char,
        } => {
            let mr = motion_range(doc.rope(), head, *motion, *count, *find_char, visual_helper);
            let (mut a, mut b) = if mr.from <= mr.to {
                (mr.from, mr.to)
            } else {
                (mr.to, mr.from)
            };
            if mr.inclusive && b < doc.len_chars() && doc.rope().char(b) != '\n' {
                b += 1;
            }
            if mr.linewise {
                let l1 = doc.char_to_line(a);
                let l2 = doc.char_to_line(b);
                a = doc.line_to_char(l1);
                b = doc.line_to_char((l2 + 1).min(doc.len_lines()));
            }
            apply_op_on_range(doc, *op, a, b, mr.linewise)
        }
        VimCommand::OperatorLine { op, count } => {
            let l1 = doc.char_to_line(head);
            let l2 = (l1 + count.saturating_sub(1)).min(doc.len_lines().saturating_sub(1));
            let a = doc.line_to_char(l1);
            let b = doc.line_to_char((l2 + 1).min(doc.len_lines()));
            if *op == Operator::Change {
                let mut end = a + doc.line_text(l2).chars().count();
                if l2 > l1 {
                    end = doc.line_to_char(l2) + doc.line_text(l2).chars().count();
                }
                apply_op_on_range(doc, *op, a, end, true)
            } else {
                apply_op_on_range(doc, *op, a, b, true)
            }
        }
        VimCommand::OperatorTextObject {
            op,
            obj,
            modifier,
            ..
        } => {
            if let Some((from, to)) = text_object_range(doc.rope(), head, *obj, *modifier) {
                apply_op_on_range(doc, *op, from, to, false)
            } else {
                out.handled = false;
                out
            }
        }
        VimCommand::DeleteChar { count, before } => {
            let line = doc.char_to_line(head);
            let lstart = doc.line_to_char(line);
            let lend = lstart + doc.line_text(line).chars().count();
            let (from, to) = if *before {
                (head.saturating_sub(*count).max(lstart), head)
            } else {
                (head, (head + *count).min(lend))
            };
            apply_op_on_range(doc, Operator::Delete, from, to, false)
        }
        VimCommand::ReplaceChar { ch, count } => {
            let line = doc.char_to_line(head);
            let lend = doc.line_to_char(line) + doc.line_text(line).chars().count();
            let end = (head + *count).min(lend);
            let n = end - head;
            if n > 0 {
                let rep: String = std::iter::repeat_n(*ch, n).collect();
                out.edits.push(TextEdit::new(head, end, rep));
                out.next_selection = Some(Selection::single(end.saturating_sub(1)));
            }
            out
        }
        VimCommand::JoinLines { count } => {
            let l1 = doc.char_to_line(head);
            let max_line = (l1 + count.saturating_sub(1)).min(doc.len_lines().saturating_sub(1));
            for l in (l1..max_line).rev() {
                let nl_pos = doc.line_to_char(l) + doc.line_text(l).chars().count();
                let next_start = doc.line_to_char(l + 1);
                let mut trim = next_start;
                while trim < doc.len_chars() && doc.rope().char(trim).is_whitespace() && doc.rope().char(trim) != '\n' {
                    trim += 1;
                }
                if nl_pos < next_start {
                    out.edits.push(TextEdit::new(nl_pos, trim, " "));
                }
            }
            out
        }
        VimCommand::Paste { before, count } => {
            let Some(reg) = &state.register else {
                return out;
            };
            let repeated = reg.text.repeat((*count).max(1));
            let pos = if reg.linewise {
                let line = doc.char_to_line(head);
                if *before {
                    doc.line_to_char(line)
                } else {
                    doc.line_to_char((line + 1).min(doc.len_lines()))
                }
            } else if *before {
                head
            } else {
                let line = doc.char_to_line(head);
                let lend = doc.line_to_char(line) + doc.line_text(line).chars().count();
                (head + 1).min(lend)
            };
            out.edits.push(TextEdit::new(pos, pos, repeated));
            out.next_selection = Some(Selection::single(pos));
            out
        }
        VimCommand::VisualOperator { op } => {
            let anchor = state.visual_anchor.unwrap_or(head);
            if selection.len() > 1 && *op != Operator::Yank {
                // VisualBlock 多光标列选择批量操作
                for range in &selection.ranges {
                    if *op == Operator::Delete || *op == Operator::Change {
                        out.edits.push(TextEdit::new(range.from(), range.to(), ""));
                    }
                }
                out.next_mode = Some(if *op == Operator::Change {
                    VimMode::Insert
                } else {
                    VimMode::Normal
                });
                out.visual_anchor = Some(None);
                out
            } else {
                let (a, b) = (anchor.min(head), anchor.max(head));
                let b_incl = if state.mode == VimMode::Visual && b < doc.len_chars() {
                    b + 1
                } else {
                    b
                };
                apply_op_on_range(doc, *op, a, b_incl, state.mode == VimMode::VisualLine)
            }
        }
        VimCommand::VisualInsert { append } => {
            let anchor = state.visual_anchor.unwrap_or(head);
            let l1 = doc.char_to_line(anchor.min(head));
            let l2 = doc.char_to_line(anchor.max(head));
            let c1 = anchor.min(head) - doc.line_to_char(doc.char_to_line(anchor.min(head)));
            let c2 = anchor.max(head) - doc.line_to_char(doc.char_to_line(anchor.max(head)));
            let col = if *append { c1.max(c2) + 1 } else { c1.min(c2) };
            let mut ranges = Vec::new();
            for line in l1..=l2 {
                let ls = doc.line_to_char(line);
                let le = ls + doc.line_text(line).chars().count();
                ranges.push(SelectionRange::cursor((ls + col).min(le)));
            }
            out.next_selection = Some(Selection {
                ranges,
                primary_index: 0,
            });
            out.next_mode = Some(VimMode::Insert);
            out.visual_anchor = Some(None);
            out
        }
    }
}
