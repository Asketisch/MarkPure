//! 实时 Markdown 编辑原语：输入、退格、智能回车、表格 Tab 跳转、格式包裹、列表切换、块上下移动、表格与图片操作。

use crate::emoji::match_trailing_shortcode;
use crate::session::TabSession;
use mt_core::document::TextEdit;
use mt_core::selection::multi::fan_out_replace;
use mt_core::selection::{DeleteDirection, Selection, SelectionRange, delete_at_selections};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinePrefixKind {
    Bullet,
    Ordered,
    Task,
    Blockquote,
}

const SYMMETRIC_PAIRS: &[char] = &['"', '\'', '`', '*', '_', '~', '='];

fn matching_close(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '<' => Some('>'),
        c if SYMMETRIC_PAIRS.contains(&c) => Some(c),
        _ => None,
    }
}

fn is_closing_char(ch: char) -> bool {
    matches!(ch, ')' | ']' | '}' | '>' | '"' | '\'' | '`' | '~' | '=')
}

/// 在所有光标/选区处插入文本，支持 Emoji `:shortcode:` 展开与自动括号配对包裹。
pub fn insert_inline_text(tab: &mut TabSession, text: &str, ts_ms: u64) {
    insert_text_with_options(tab, text, true, ts_ms);
}

pub fn insert_text_with_options(tab: &mut TabSession, text: &str, auto_close: bool, ts_ms: u64) {
    if text.is_empty() {
        return;
    }
    // 1. 单字符触发的 emoji 短代码（如 `:smile:` + 空格）
    if tab.selection.len() == 1
        && tab.selection.primary().is_some_and(|r| r.is_cursor)
        && matches!(text, " " | "\t" | "\n")
    {
        let head = tab.selection.primary_position().unwrap_or(0);
        if let Some((start, end, emoji)) = match_trailing_shortcode(&tab.document, head) {
            tab.document.replace(start, end, emoji);
            let next_pos = start + emoji.chars().count();
            tab.selection = Selection::single(next_pos);
            tab.commit_snapshot(ts_ms);
            return;
        }
    }

    // 2. 单字符自动闭合/跳过/包裹
    if auto_close && text.chars().count() == 1 {
        let ch = text.chars().next().unwrap();
        if tab.selection.len() == 1
            && let Some(primary) = tab.selection.primary().cloned()
        {
            if !primary.is_cursor {
                if let Some(close) = matching_close(ch) {
                    let inner = tab
                        .document
                        .rope()
                        .slice(primary.from()..primary.to())
                        .to_string();
                    let wrapped = format!("{ch}{inner}{close}");
                    tab.document.replace(primary.from(), primary.to(), &wrapped);
                    tab.selection = Selection {
                        ranges: vec![SelectionRange::new(
                            primary.from() + 1,
                            primary.from() + 1 + inner.chars().count(),
                        )],
                        primary_index: 0,
                    };
                    tab.commit_snapshot(ts_ms);
                    return;
                }
            } else {
                let head = primary.head;
                if is_closing_char(ch) && head < tab.document.len_chars() && tab.document.rope().char(head) == ch {
                    tab.selection = Selection::single(head + 1);
                    return;
                }
                let in_code = is_caret_in_code(tab, head);
                let skip_pair = in_code && matches!(ch, '`' | '*' | '_' | '~' | '=' | '<');
                if !skip_pair && let Some(close) = matching_close(ch) {
                    let pair = format!("{ch}{close}");
                    tab.document.insert(head, &pair);
                    tab.selection = Selection::single(head + 1);
                    tab.commit_snapshot(ts_ms);
                    return;
                }
            }
        }
    }

    // 3. 通用（含多光标）批量替换并推进所有光标
    let next_sel = fan_out_replace(&mut tab.document, &tab.selection, text);
    tab.selection = next_sel;
    tab.commit_snapshot(ts_ms);
}

fn is_caret_in_code(tab: &TabSession, head_char: usize) -> bool {
    let head_byte = tab.document.char_to_byte(head_char);
    tab.parsed.blocks.iter().enumerate().any(|(i, b)| {
        matches!(b, markdown::ast::MdBlock::CodeBlock { .. })
            && tab.parsed.ranges.get(i).is_some_and(|r| head_byte >= r.start && head_byte <= r.end)
    })
}

/// 退格键（支持空对称配对一键成对删除及多光标同步退格）。
pub fn backspace(tab: &mut TabSession, auto_pair: bool, ts_ms: u64) {
    if auto_pair
        && tab.selection.len() == 1
        && let Some(r) = tab.selection.primary()
        && r.is_cursor
        && r.head > 0
        && r.head < tab.document.len_chars()
    {
        let prev = tab.document.rope().char(r.head - 1);
        let next = tab.document.rope().char(r.head);
        if matching_close(prev) == Some(next) {
            tab.document.remove(r.head - 1, r.head + 1);
            tab.selection = Selection::single(r.head - 1);
            tab.commit_snapshot(ts_ms);
            return;
        }
    }
    delete_at_selections(&mut tab.document, &mut tab.selection, DeleteDirection::Backward);
    tab.commit_snapshot(ts_ms);
}

pub fn delete_forward(tab: &mut TabSession, ts_ms: u64) {
    delete_at_selections(&mut tab.document, &mut tab.selection, DeleteDirection::Forward);
    tab.commit_snapshot(ts_ms);
}

/// 智能回车：续写无序列表 / 任务清单 / 自增有序列表 / 引用块；空列表项再按回车自动退出列表。
pub fn smart_enter(tab: &mut TabSession, ts_ms: u64) {
    if tab.selection.len() > 1 {
        insert_text_with_options(tab, "\n", false, ts_ms);
        return;
    }
    let head = tab.selection.primary_position().unwrap_or(0);
    // 先尝试 `:emoji:` + Enter
    if let Some((start, end, emoji)) = match_trailing_shortcode(&tab.document, head) {
        tab.document.replace(start, end, &format!("{emoji}\n"));
        tab.selection = Selection::single(start + emoji.chars().count() + 1);
        tab.commit_snapshot(ts_ms);
        return;
    }

    let line_idx = tab.document.char_to_line(head);
    let line_start = tab.document.line_to_char(line_idx);
    let line_text = tab.document.line_text(line_idx);
    let col = head.saturating_sub(line_start);

    if let Some((indent, marker, is_empty_item)) = detect_continuation(&line_text, col) {
        if is_empty_item {
            let line_end = line_start + line_text.chars().count();
            tab.document.replace(line_start, line_end, "");
            tab.selection = Selection::single(line_start);
        } else {
            let ins = format!("\n{indent}{marker}");
            tab.document.insert(head, &ins);
            tab.selection = Selection::single(head + ins.chars().count());
        }
        tab.commit_snapshot(ts_ms);
        return;
    }

    insert_text_with_options(tab, "\n", false, ts_ms);
}

fn detect_continuation(line: &str, col_chars: usize) -> Option<(String, String, bool)> {
    let trimmed_ws: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let ws_len = trimmed_ws.chars().count();
    let rest: String = line.chars().skip(ws_len).collect();

    if (rest.starts_with("- [ ] ") || rest.starts_with("- [x] ") || rest.starts_with("- [X] "))
        && col_chars >= ws_len + 6
    {
        let empty = rest[6..].trim().is_empty();
        return Some((trimmed_ws, "- [ ] ".to_string(), empty));
    }
    for prefix in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(prefix)
            && col_chars >= ws_len + prefix.chars().count()
        {
            return Some((trimmed_ws, prefix.to_string(), after.trim().is_empty()));
        }
    }
    if let Some(after) = rest.strip_prefix("> ") {
        return Some((trimmed_ws, "> ".to_string(), after.trim().is_empty()));
    }
    // 有序列表 `1. `
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() && rest[digits.len()..].starts_with(". ") {
        let num: usize = digits.parse().unwrap_or(1);
        let after = &rest[digits.len() + 2..];
        return Some((trimmed_ws, format!("{}. ", num + 1), after.trim().is_empty()));
    }
    None
}

/// 智能 Tab / Shift+Tab：在表格行内跳至上一/下一单元格；否则执行缩进/反缩进。
pub fn smart_tab(tab: &mut TabSession, shift: bool, soft_tabs: bool, tab_size: u8, ts_ms: u64) {
    let head = tab.selection.primary_position().unwrap_or(0);
    let line = tab.document.char_to_line(head);
    let text = tab.document.line_text(line);
    if text.trim_start().starts_with('|')
        && let Some(next_pos) = step_table_cell(&tab.document, head, shift)
    {
        tab.selection = Selection::single(next_pos);
        return;
    }
    let indent_str = if soft_tabs {
        " ".repeat(tab_size.max(2) as usize)
    } else {
        "\t".to_string()
    };
    let line_start = tab.document.line_to_char(line);
    if shift {
        let remove_cnt = if text.starts_with(&indent_str) {
            indent_str.chars().count()
        } else if text.starts_with('\t') || text.starts_with(' ') {
            1
        } else {
            0
        };
        if remove_cnt > 0 {
            tab.document.remove(line_start, line_start + remove_cnt);
            tab.selection = Selection::single(head.saturating_sub(remove_cnt));
            tab.commit_snapshot(ts_ms);
        }
    } else if tab.selection.len() == 1 && !tab.document.line_text(line).trim_start().starts_with(['-', '*', '+']) {
        insert_text_with_options(tab, &indent_str, false, ts_ms);
    } else {
        tab.document.insert(line_start, &indent_str);
        tab.selection = Selection::single(head + indent_str.chars().count());
        tab.commit_snapshot(ts_ms);
    }
}

fn step_table_cell(doc: &mt_core::Document, head: usize, backward: bool) -> Option<usize> {
    let line = doc.char_to_line(head);
    let max_l = doc.len_lines();
    let search_lines = if backward {
        (0..=line).rev().take(3).collect::<Vec<_>>()
    } else {
        (line..max_l).take(3).collect::<Vec<_>>()
    };
    for l in search_lines {
        let txt = doc.line_text(l);
        if !txt.trim_start().starts_with('|') {
            break;
        }
        let ls = doc.line_to_char(l);
        let pipes: Vec<usize> = txt.char_indices().filter(|&(_, c)| c == '|').map(|(i, _)| ls + txt[..i].chars().count()).collect();
        if !backward {
            if let Some(&p) = pipes.iter().find(|&&p| p > head && p + 2 <= ls + txt.chars().count()) {
                return Some((p + 2).min(ls + txt.chars().count()));
            }
        } else if let Some(&p) = pipes.iter().rev().find(|&&p| p + 1 < head) {
            return Some(p + 2);
        }
    }
    None
}

/// 切换行内 Markdown 包裹标记（`**` / `*` / `~~` / `` ` `` / `==` / `^` / `~`）。
pub fn toggle_inline_wrap(tab: &mut TabSession, marker: &str, ts_ms: u64) {
    let mlen = marker.chars().count();
    let mut edits = Vec::new();
    let mut next_ranges = Vec::new();
    let mut shift: isize = 0;
    let mut ranges = tab.selection.ranges.clone();
    ranges.sort_by_key(|r| r.from());

    for r in ranges {
        let from = r.from().min(tab.document.len_chars());
        let to = r.to().min(tab.document.len_chars());
        let has_outer = from >= mlen
            && to + mlen <= tab.document.len_chars()
            && tab.document.rope().slice(from - mlen..from) == marker
            && tab.document.rope().slice(to..to + mlen) == marker;
        if has_outer {
            edits.push(TextEdit::new(from - mlen, from, ""));
            edits.push(TextEdit::new(to, to + mlen, ""));
            let nf = (from as isize - mlen as isize + shift).max(0) as usize;
            let nt = (to as isize - mlen as isize + shift).max(0) as usize;
            next_ranges.push(SelectionRange::new(nf, nt));
            shift -= (mlen * 2) as isize;
        } else {
            let inner = tab.document.rope().slice(from..to).to_string();
            edits.push(TextEdit::new(from, to, format!("{marker}{inner}{marker}")));
            let nf = (from as isize + mlen as isize + shift).max(0) as usize;
            let nt = nf + inner.chars().count();
            next_ranges.push(SelectionRange::new(nf, nt));
            shift += (mlen * 2) as isize;
        }
    }
    tab.document.apply_edits(&edits);
    if !next_ranges.is_empty() {
        tab.selection = Selection {
            ranges: next_ranges,
            primary_index: 0,
        };
    }
    tab.commit_snapshot(ts_ms);
}

/// 切换当前行的标题级别（0 = 普通段落，1..=6 = `#`..`######`）。
pub fn toggle_heading(tab: &mut TabSession, level: u8, ts_ms: u64) {
    let head = tab.selection.primary_position().unwrap_or(0);
    let line = tab.document.char_to_line(head);
    let ls = tab.document.line_to_char(line);
    let txt = tab.document.line_text(line);
    let old_hashes = txt.chars().take_while(|c| *c == '#').count();
    let old_prefix = if (1..=6).contains(&old_hashes) && txt.chars().nth(old_hashes) == Some(' ') {
        old_hashes + 1
    } else {
        0
    };
    let target = if level == 0 || old_hashes as u8 == level {
        String::new()
    } else {
        format!("{} ", "#".repeat(level.min(6) as usize))
    };
    tab.document.replace(ls, ls + old_prefix, &target);
    let delta = target.chars().count() as isize - old_prefix as isize;
    tab.selection = Selection::single((head as isize + delta).max(ls as isize) as usize);
    tab.commit_snapshot(ts_ms);
}

/// 切换列表/引用行前缀。
pub fn toggle_line_prefix(tab: &mut TabSession, kind: LinePrefixKind, ts_ms: u64) {
    let head = tab.selection.primary_position().unwrap_or(0);
    let line = tab.document.char_to_line(head);
    let ls = tab.document.line_to_char(line);
    let txt = tab.document.line_text(line);
    let prefix = match kind {
        LinePrefixKind::Bullet => "- ",
        LinePrefixKind::Ordered => "1. ",
        LinePrefixKind::Task => "- [ ] ",
        LinePrefixKind::Blockquote => "> ",
    };
    if txt.starts_with(prefix) {
        let len = prefix.chars().count();
        tab.document.remove(ls, ls + len);
        tab.selection = Selection::single(head.saturating_sub(len));
    } else {
        tab.document.insert(ls, prefix);
        tab.selection = Selection::single(head + prefix.chars().count());
    }
    tab.commit_snapshot(ts_ms);
}
