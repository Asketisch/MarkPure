//! 与平台无关的文本实现：语言判定、CJK 分段、UTF-16 → UTF-8 偏移映射。
//!
//! 这些实现原本埋在 macOS 桥接模块里，只有 macOS 构建才能运行测试。
//! 现在它们是 [`crate::check_spelling`] 这道深 seam 私有的实现细节：
//! 两个 adapter（macOS 原生 adapter 与内置英文词典 adapter）都从这里
//! 取得分段与偏移换算， locality 集中在一处。

use crate::types::SpellError;

/// 语言是否为英文（`en` / `en-US` / `en-GB` …）。
pub(crate) fn is_english(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("en") || lang.to_ascii_lowercase().starts_with("en-")
}

/// 把文本切成若干**非 CJK 连续片段**，返回 (起始字节偏移, 片段)。
///
/// CJK 字符（含 CJK 标点与全角符号）充当分隔符，其余字符
/// （ASCII 与其它 Unicode）保持原样——这样英文单词不会被切断。
/// 英文词典 adapter 借此在长段中文里仍能逐词检查夹在中间的英文。
pub(crate) fn non_cjk_segments(text: &str) -> Vec<(usize, &str)> {
    let mut segments = Vec::new();
    let mut seg_start: Option<usize> = None;
    for (byte_idx, ch) in text.char_indices() {
        if is_cjk_char(ch) {
            if let Some(start) = seg_start.take() {
                segments.push((start, &text[start..byte_idx]));
            }
        } else if seg_start.is_none() {
            seg_start = Some(byte_idx);
        }
    }
    if let Some(start) = seg_start {
        segments.push((start, &text[start..]));
    }
    segments
}

/// 是否为 CJK 字符（含 CJK 标点与全角形式）。
pub(crate) fn is_cjk_char(ch: char) -> bool {
    let c = ch as u32;
    (0x4E00..=0x9FFF).contains(&c)      // 汉字
        || (0x3400..=0x4DBF).contains(&c)  // 扩展 A
        || (0x3040..=0x30FF).contains(&c)  // 日文假名
        || (0xAC00..=0xD7AF).contains(&c)  // 韩文
        || (0x3000..=0x303F).contains(&c)  // CJK 标点
        || (0xFF00..=0xFFEF).contains(&c)  // 全角形式
}

/// 为给定字符串构建 UTF-16 编码单元偏移 → UTF-8 字节偏移的映射。
/// 最后一项映射字符串结束位置，使 `[..end]` 切片无需特殊处理。
///
/// 两种编码均按编码单元计数，因此映射共有
/// `text.encode_utf16().count() + 1` 项。对 ASCII + BMP 中日韩
/// 文本——最常见的情形——每个字符贡献 1 个 UTF-16 单元和 1-3 个
/// UTF-8 字节；对 emoji（2 个 UTF-16 代理单元）我们记录两个代理
/// 位置都指向 emoji UTF-8 字节的起始，从而保持不变量
/// `map[location + length]` == 「范围最后一个字符之后的那个字节」。
///
/// 仅 macOS 原生 adapter 消费（NSSpellChecker 的 NSRange 是 UTF-16 偏移）；
/// 非 macOS 平台上没有调用方，靠 `#[cfg_attr]` 只在 macOS 编译，避免
/// Linux/Windows 的 `-D dead_code` 误报，测试仍在各平台跑。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn build_utf16_to_utf8_map(text: &str) -> Vec<usize> {
    let mut map = Vec::with_capacity(text.len() + 1);
    for (byte_idx, ch) in text.char_indices() {
        // 一个字符是 1 或 2 个 UTF-16 单元。为每个代理单元压入
        // 一个条目，使 NSRange 偏移落在 emoji 中间也不会 panic。
        for _ in 0..ch.len_utf16() {
            map.push(byte_idx);
        }
    }
    map.push(text.len());
    map
}

/// 把片段内偏移回基到整段原文的偏移。seam 拥有 offset re-basing，
/// adapter 只需报告局部偏移。
pub(crate) fn rebase_errors(errors: &mut [SpellError], base: usize) {
    for e in errors {
        e.start += base;
        e.end += base;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_utf16_to_utf8_map_ascii() {
        let map = build_utf16_to_utf8_map("hello");
        assert_eq!(map, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn test_utf16_to_utf8_map_cjk() {
        // 每个中日韩字符占 3 个 UTF-8 字节、1 个 UTF-16 单元。
        let map = build_utf16_to_utf8_map("你好");
        assert_eq!(map, vec![0, 3, 6]);
    }

    #[test]
    fn test_utf16_to_utf8_map_mixed() {
        // 'a' 1 字节 1 单元；'你' 3 字节 1 单元；'b' 1 字节 1 单元
        let map = build_utf16_to_utf8_map("a你b");
        assert_eq!(map, vec![0, 1, 4, 5]);
    }

    #[test]
    fn segments_split_on_cjk_and_keep_ascii_words_intact() {
        let text = "中文 recieve 中文";
        let segs = non_cjk_segments(text);
        assert_eq!(segs.len(), 1, "{segs:?}");
        assert_eq!(segs[0].0, 6);
        assert_eq!(segs[0].1, " recieve ");
    }

    #[test]
    fn segments_offsets_are_byte_offsets_into_original() {
        let text = "中文中文中文 recieve";
        let segs = non_cjk_segments(text);
        assert_eq!(segs.len(), 1);
        let (offset, seg) = segs[0];
        assert_eq!(&text[offset..offset + seg.len()], seg);
        assert!(seg.contains("recieve"));
    }

    #[test]
    fn pure_ascii_text_is_one_segment() {
        let text = "hello recieve world";
        let segs = non_cjk_segments(text);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].0, 0);
        assert_eq!(segs[0].1, text);
    }

    #[test]
    fn cjk_punctuation_and_fullwidth_also_split() {
        let segs = non_cjk_segments("你好，world");
        assert_eq!(segs.len(), 1, "{segs:?}");
        assert_eq!(segs[0].1, "world");
        assert!(is_cjk_char('。'));
        assert!(is_cjk_char('，'));
        assert!(!is_cjk_char('a'));
        assert!(!is_cjk_char('é'));
    }

    #[test]
    fn english_language_detection() {
        assert!(is_english("en"));
        assert!(is_english("en-US"));
        assert!(is_english("EN"));
        assert!(!is_english("zh-CN"));
        assert!(!is_english("ja"));
    }

    #[test]
    fn rebase_shifts_both_offsets() {
        let mut errors = vec![SpellError {
            word: "x".into(),
            start: 1,
            end: 2,
            suggestions: Vec::new(),
        }];
        rebase_errors(&mut errors, 6);
        assert_eq!((errors[0].start, errors[0].end), (7, 8));
    }
}
