//! 编辑器补全弹层（`/` 快速插入、`[[` 双链）的有效性：弹层只在光标仍对着唤起它的
//! 那段文字时才有意义。
//!
//! 回归：弹层打开后用方向键、⌘↓ 把光标挪走，弹层不收起；此时按回车，「触发字符
//! 到当前光标」之间的内容被整段删掉换成模板（打 `/tab` → ⌘↓ → 回车，后面的文字
//! 全没了）。每次按键、每一帧渲染都先做这道校验。

use crate::state::EditorPopup;
use mp_editor::TabSession;

/// 光标是否紧跟在「触发字符 + 查询」之后，且文档里那几个字符没被改掉。
/// 右键菜单等与光标无关的弹层恒为有效。
pub fn popup_still_valid(tab: &TabSession, pop: &EditorPopup) -> bool {
    let (trigger, query, opens): (usize, &str, &str) = match pop {
        EditorPopup::QuickInsert { trigger_char, query } => (*trigger_char, query, "/"),
        EditorPopup::WikiLink { trigger_char, query } => (*trigger_char, query, "[["),
        _ => return true,
    };
    let Some(caret) = tab.selection.primary_position() else {
        return false;
    };
    let doc = &tab.document;
    let opens = opens.chars().count();
    // 双链的触发字符是两个 `[` 里的第一个；快速插入的也可能是 `@`。
    let trigger_ok = match pop {
        EditorPopup::QuickInsert { trigger_char, .. } => matches!(doc.rope().get_char(*trigger_char), Some('/' | '@')),
        _ => doc.rope().slice(trigger..trigger + opens) == "[[",
    };
    trigger_ok
        && trigger + opens + query.chars().count() == caret
        && caret <= doc.len_chars()
        && doc.rope().slice(trigger + opens..caret) == *query
}

#[cfg(test)]
mod tests {
    use super::*;
    use mp_editor::insert_inline_text;
    use mt_core::selection::Selection;

    fn typed(text: &str) -> TabSession {
        let mut tab = TabSession::new_untitled("t", false, 100);
        insert_inline_text(&mut tab, text, 200);
        tab
    }

    #[test]
    fn popup_is_valid_only_while_the_caret_sits_right_after_the_query() {
        // `A/tab B`：触发字符在下标 1，查询 `tab` 之后光标在下标 5。
        let mut tab = typed("A/tab B");
        let pop = EditorPopup::QuickInsert { trigger_char: 1, query: "tab".into() };
        tab.selection = Selection::single(5);
        assert!(popup_still_valid(&tab, &pop), "刚打完查询");
        // 光标挪走：行尾、行首、文档里的任何别处。
        for caret in [0, 1, 4, 6, 7] {
            tab.selection = Selection::single(caret);
            assert!(!popup_still_valid(&tab, &pop), "光标在 {caret}");
        }
        tab.selection = Selection::single(5);
        // 文档被改掉（撤销、删除）：触发文字不在了。
        tab.selection = Selection::single(1);
        insert_inline_text(&mut tab, "x", 300);
        tab.selection = Selection::single(6);
        assert!(!popup_still_valid(&tab, &pop), "触发字符被换掉");
        assert!(popup_still_valid(&tab, &EditorPopup::QuickInsert { trigger_char: 2, query: "tab".into() }), "触发字符挪了位置就按新位置算");

        // 越界的触发位置不 panic，按无效处理。
        assert!(!popup_still_valid(&tab, &EditorPopup::QuickInsert { trigger_char: 99, query: String::new() }));
    }

    #[test]
    fn wikilink_popup_counts_the_auto_paired_brackets() {
        // `[[tar]]`：触发是下标 0 的 `[`，查询之后光标在下标 5（闭合括号之前）。
        let mut tab = typed("[[tar]]");
        let pop = EditorPopup::WikiLink { trigger_char: 0, query: "tar".into() };
        tab.selection = Selection::single(5);
        assert!(popup_still_valid(&tab, &pop));
        // 只有一个 `[`：不是双链的触发。
        assert!(!popup_still_valid(&tab, &EditorPopup::WikiLink { trigger_char: 1, query: "tar".into() }));
    }

    #[test]
    fn context_menus_do_not_depend_on_the_caret() {
        let tab = typed("正文");
        let pos = gpui_kit::point(gpui_kit::px(10.0), gpui_kit::px(20.0));
        assert!(popup_still_valid(&tab, &EditorPopup::ContextMenu(pos)));
    }
}
