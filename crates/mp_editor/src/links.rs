//! 插入链接与图片：选中的文字成为链接文字 / 替代文字。
//!
//! 回归：「插入链接」弹窗永远插入一段写死的 `[link](url)`，不看当前选区——选中一段
//! 文字再点插入，选中的文字被整段替换掉。

use crate::session::TabSession;
use mt_core::selection::{Selection, SelectionRange};

/// 没填地址时链接用的示例地址（沿用原有行为）。
const EXAMPLE_URL: &str = "https://example.com";

/// 插入 Markdown 链接（`image = false`）或图片（`image = true`），作用在主选区上。
///
/// - 有选区：选中的文字作为链接文字 / 替代文字，光标落在插入的内容之后。
/// - 没有选区：链接插入占位文字 `link` 并选中它（接着打字就是链接文字）；图片的
///   替代文字留空，光标落在方括号里。
/// - `url` 为空：链接用示例地址；图片没有地址就没有意义，不插入。
///
/// 返回是否插入了内容。
pub fn insert_link(tab: &mut TabSession, url: &str, image: bool, ts_ms: u64) -> bool {
    let Some(picked) = tab.selection.primary().cloned() else { return false };
    let len = tab.document.len_chars();
    let (from, to) = (picked.from().min(len), picked.to().min(len));
    let picked_text = tab.document.rope().slice(from..to).to_string();
    let url = url.trim();
    if image && url.is_empty() {
        return false;
    }
    let url = if url.is_empty() { EXAMPLE_URL } else { url };
    let mark = if image { "!" } else { "" };
    // `inside`：插入之后落在括号里的那段位置（相对插入内容的起点），没有就是光标在末尾。
    let (md, inside) = if picked_text.is_empty() {
        if image {
            (format!("{mark}[]({url})"), Some((2, 2)))
        } else {
            (format!("{mark}[link]({url})"), Some((1, 5)))
        }
    } else {
        (format!("{mark}[{picked_text}]({url})"), None)
    };
    tab.document.replace(from, to, &md);
    tab.selection = match inside {
        // 插入的内容从 `from` 开始：括号里的位置要加上这个偏移。
        Some((a, b)) => Selection { ranges: vec![SelectionRange::new(from + a, from + b)], primary_index: 0 },
        None => Selection::single(from + md.chars().count()),
    };
    tab.commit_snapshot(ts_ms);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_ops::insert_inline_text;

    fn typed(text: &str) -> TabSession {
        let mut tab = TabSession::new_untitled("t-link", false, 100);
        insert_inline_text(&mut tab, text, 200);
        tab
    }

    fn pick(tab: &mut TabSession, a: usize, b: usize) {
        tab.selection = Selection { ranges: vec![SelectionRange::new(a, b)], primary_index: 0 };
    }

    /// 整行文字，光标画成 `‸`。
    fn caret_line(tab: &TabSession) -> String {
        let text = tab.document.text_normalized();
        let head = tab.selection.primary_position().unwrap_or(0);
        let byte = tab.document.char_to_byte(head);
        format!("{}‸{}", &text[..byte], &text[byte..])
    }

    #[test]
    fn selected_text_becomes_the_link_text() {
        let mut tab = typed("看 MarkPure 文档\n");
        pick(&mut tab, 2, 10);
        assert!(insert_link(&mut tab, " https://markpure.app ", false, 300));
        assert_eq!(tab.document.text_normalized(), "看 [MarkPure](https://markpure.app) 文档\n");
        assert_eq!(caret_line(&tab), "看 [MarkPure](https://markpure.app)‸ 文档\n", "光标落在链接之后");

        // 反向选出来的选区同样算选区。
        pick(&mut tab, 0, 1);
        tab.selection.ranges[0] = SelectionRange::new(1, 0);
        insert_link(&mut tab, "x.md", false, 400);
        assert_eq!(tab.document.text_normalized(), "[看](x.md) [MarkPure](https://markpure.app) 文档\n");

        // 图片：选中的文字是替代文字。
        let mut pic = typed("封面\n");
        pick(&mut pic, 0, 2);
        assert!(insert_link(&mut pic, "images/cover.png", true, 300));
        assert_eq!(pic.document.text_normalized(), "![封面](images/cover.png)\n");
        assert_eq!(caret_line(&pic), "![封面](images/cover.png)‸\n");
    }

    #[test]
    fn without_a_selection_the_text_to_fill_in_is_ready() {
        let mut tab = typed("见\n");
        tab.selection = Selection::single(1);
        assert!(insert_link(&mut tab, "https://a.b", false, 300));
        // 占位文字 `link` 选中：接着打字就是链接文字。
        assert_eq!(tab.document.text_normalized(), "见[link](https://a.b)\n");
        assert_eq!(tab.selection.primary().map(|r| (r.from(), r.to())), Some((2, 6)));
        insert_inline_text(&mut tab, "官网", 400);
        assert_eq!(tab.document.text_normalized(), "见[官网](https://a.b)\n");

        // 图片的替代文字留空，光标落在方括号里。
        let mut pic = typed("图\n");
        pic.selection = Selection::single(1);
        assert!(insert_link(&mut pic, "a.png", true, 300));
        assert_eq!(caret_line(&pic), "图![‸](a.png)\n");
        insert_inline_text(&mut pic, "示意图", 400);
        assert_eq!(pic.document.text_normalized(), "图![示意图](a.png)\n");
    }

    #[test]
    fn an_empty_address_keeps_the_old_default_for_links_and_skips_images() {
        let mut tab = typed("a\n");
        tab.selection = Selection::single(1);
        assert!(insert_link(&mut tab, "   ", false, 300));
        assert_eq!(tab.document.text_normalized(), "a[link](https://example.com)\n");

        let mut pic = typed("a\n");
        pic.selection = Selection::single(1);
        assert!(!insert_link(&mut pic, "", true, 300));
        assert_eq!(pic.document.text_normalized(), "a\n", "没有地址的图片不插入");
        assert_eq!(pic.selection, Selection::single(1));
    }
}
