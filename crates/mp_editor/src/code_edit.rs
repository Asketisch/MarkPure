//! 代码块里的回车与 Tab：代码就是代码，不走 Markdown 的列表 / 引用续写。
//!
//! 回归：代码块里一行 `- item` 行尾按回车会续写出 `- `；回车不保留缩进，写几行带层级
//! 的代码每行都要手工缩进。

use crate::live_ops::is_caret_in_code;
use crate::session::TabSession;
use mt_core::selection::Selection;

/// 光标是否在代码块的代码行上（不在围栏行上：围栏后面回车是另起一段）。
pub(crate) fn caret_on_code_line(tab: &TabSession, head: usize) -> bool {
    if !is_caret_in_code(tab, head) {
        return false;
    }
    let line = tab.document.line_text(tab.document.char_to_line(head));
    let trimmed = line.trim_start();
    !(trimmed.starts_with("```") || trimmed.starts_with("~~~"))
}

/// 代码块里的回车：另起一行并沿用这一行的缩进；光标前是开括号时再缩进一级，夹在
/// 一对括号中间时闭合括号退回上一级、另起一行。
///
/// 返回 `false` 表示光标不在代码行上，调用方按常规处理。`unit` 是一级缩进的文本。
pub(crate) fn enter_in_code(tab: &mut TabSession, unit: &str, ts_ms: u64) -> bool {
    let Some(head) = tab.selection.primary_position() else { return false };
    if tab.selection.len() != 1 || !caret_on_code_line(tab, head) {
        return false;
    }
    let line = tab.document.char_to_line(head);
    let line_start = tab.document.line_to_char(line);
    let line_text = tab.document.line_text(line);
    let line_text = line_text.trim_end_matches(['\r', '\n']);
    let chars: Vec<char> = line_text.chars().collect();
    let col = head.saturating_sub(line_start);
    let indent: String = chars.iter().take_while(|c| **c == ' ' || **c == '\t').collect();
    let closer = match col.checked_sub(1).and_then(|i| chars.get(i)) {
        Some('{') => Some('}'),
        Some('(') => Some(')'),
        Some('[') => Some(']'),
        _ => None,
    };
    let after: String = chars.iter().skip(col).collect();
    let (ins, caret) = match closer {
        // `{‸}`：开括号、缩进一级的空行、闭合括号各占一行。
        Some(c) if !after.trim().is_empty() && after.trim() == c.to_string() => {
            let deep = format!("{indent}{unit}");
            (format!("\n{deep}\n{indent}"), head + 1 + deep.chars().count())
        }
        Some(_) => {
            let deep = format!("{indent}{unit}");
            (format!("\n{deep}"), head + 1 + deep.chars().count())
        }
        None => (format!("\n{indent}"), head + 1 + indent.chars().count()),
    };
    tab.document.insert(head, &ins);
    tab.selection = Selection::single(caret);
    tab.commit_snapshot(ts_ms);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_ops::{insert_inline_text, smart_enter, smart_tab};

    fn typed(text: &str) -> TabSession {
        let mut tab = TabSession::new_untitled("t-code", false, 100);
        insert_inline_text(&mut tab, text, 200);
        tab.ensure_parsed();
        tab
    }

    fn at(tab: &mut TabSession, needle: &str, offset: usize) {
        let text = tab.document.text_normalized();
        let byte = text.find(needle).unwrap() + offset;
        tab.selection = Selection::single(tab.document.byte_to_char(byte));
    }

    fn enter(tab: &mut TabSession) {
        smart_enter(tab, "    ", 300);
    }

    #[test]
    fn enter_inside_a_code_block_does_not_continue_a_list() {
        // `- item`、`> `、`1. ` 在代码块里只是代码。
        let mut tab = typed("```txt\n- item\n> 引用\n1. 第一\n```\n");
        at(&mut tab, "- item", 6);
        enter(&mut tab);
        assert_eq!(tab.document.text_normalized(), "```txt\n- item\n\n> 引用\n1. 第一\n```\n");
        assert_eq!(tab.selection.primary_position(), Some(14), "光标在新的空行上");

        // 代码块外照常续写列表。
        let mut plain = typed("- item\n");
        at(&mut plain, "- item", 6);
        enter(&mut plain);
        assert_eq!(plain.document.text_normalized(), "- item\n- \n");
    }

    #[test]
    fn enter_keeps_the_indentation_and_indents_after_an_opener() {
        let mut tab = typed("```rust\nfn main() {\n}\n```\n");
        at(&mut tab, "fn main() {", "fn main() {".len());
        enter(&mut tab);
        assert_eq!(tab.document.text_normalized(), "```rust\nfn main() {\n    \n}\n```\n", "一对括号之间回车：中间一行缩进一级");
        assert_eq!(tab.selection.primary_position(), Some(tab.document.byte_to_char("```rust\nfn main() {\n    ".len())));
        insert_inline_text(&mut tab, "let x = (", 400);
        enter(&mut tab);
        assert_eq!(
            tab.document.text_normalized(),
            "```rust\nfn main() {\n    let x = (\n        \n}\n```\n",
            "开括号后面再缩进一级"
        );
        insert_inline_text(&mut tab, "1", 500);
        // 硬 Tab 做缩进单位也行。
        smart_enter(&mut tab, "\t", 600);
        assert_eq!(
            tab.document.text_normalized(),
            "```rust\nfn main() {\n    let x = (\n        1\n        \n}\n```\n",
            "普通位置回车沿用上一行的缩进"
        );
    }

    #[test]
    fn fence_lines_are_not_code() {
        let mut tab = typed("```txt\ncode\n```\n后文\n");
        // 开头围栏行尾回车：普通换行（下一行就是空的代码行，结果一样，但不能多缩进）。
        at(&mut tab, "```txt", 6);
        enter(&mut tab);
        assert_eq!(tab.document.text_normalized(), "```txt\n\ncode\n```\n后文\n");
        // 闭合围栏行尾回车：另起一行，不缩进、不续写。
        let mut tab = typed("```txt\n  code\n```\n后文\n");
        at(&mut tab, "```\n后文", 3);
        enter(&mut tab);
        assert_eq!(tab.document.text_normalized(), "```txt\n  code\n```\n\n后文\n");
    }

    #[test]
    fn tab_indents_at_the_caret_even_when_the_code_line_looks_like_a_list() {
        let mut tab = typed("```txt\n- item\n```\n");
        at(&mut tab, "- item", "- ".len());
        smart_tab(&mut tab, false, true, 2, 300);
        assert_eq!(tab.document.text_normalized(), "```txt\n-   item\n```\n", "缩进插在光标处，不是行首");
        // Shift+Tab 反缩进照旧在行首生效。
        let mut tab = typed("```txt\n    - item\n```\n");
        at(&mut tab, "- item", 0);
        smart_tab(&mut tab, true, true, 2, 300);
        assert_eq!(tab.document.text_normalized(), "```txt\n  - item\n```\n");
    }
}
