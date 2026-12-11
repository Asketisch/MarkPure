//! PDF 正文的换行：实现位于 deep `script` 模块（与字体判定共用一张字符表）。
//! 本模块只保留窄 seam 的重导出，使既有调用点与测试路径稳定。

#[allow(unused_imports)]
pub(crate) use crate::script::{char_units, wrap_text};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_at_space() {
        // max_chars=2：`"aa "`（含空格）恰好占满 2 个单位，
        // 下一个词从新行开始。
        let out = wrap_text("aa bb cc dd", 2);
        assert_eq!(out, vec!["aa", "bb", "cc", "dd"]);
    }

    #[test]
    fn single_line_when_fits() {
        assert_eq!(wrap_text("short", 20), vec!["short"]);
    }

    #[test]
    fn wraps_cjk_without_spaces() {
        // 无空格的 CJK 文本必须硬断行，而不是整体溢出。
        let cjk: String = std::iter::repeat_n('汉', 50).collect();
        let out = wrap_text(&cjk, 20);
        assert!(out.len() >= 2, "expected multiple lines, got {}", out.len());
        for line in &out {
            let units: usize = line.chars().map(char_units).sum();
            assert!(units <= 20, "line overflows width: {line:?}");
        }
    }

    #[test]
    fn long_ascii_word_overflows_rather_than_splits() {
        let out = wrap_text("abcdefghij short", 4);
        // 10 字母的长词无处可断，整词占一行（溢出可接受）。
        assert_eq!(out.first().map(String::as_str), Some("abcdefghij"));
    }
}
