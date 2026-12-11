//! 拼写检查的入口。
//!
//! [`check_spelling`] 是唯一深 seam：它拥有语言路由、CJK 分段与
//! UTF-16 → UTF-8 偏移回基。两个 adapter 坐在它后面——macOS 原生
//! adapter（`macos` 模块，仅 macOS 编译）与内置英文词典 adapter
//!（`english` 模块，所有平台）。调用方只需一个 interface，不必知道
//! 系统检查器的线程约束或 CJK 段落的分段规则。
//!
//! 子模块：
//!
//! - `types` —— 线上传输类型（`SpellError`、`SpellCheckResult`、
//!   `Language`）
//! - `text` —— 与平台无关的分段 / 偏移实现，两个 adapter 共用
//! - `english` —— 内置英文字典 + Levenshtein 建议
//! - `macos` —— `NSSpellChecker` 桥接（仅 macOS）

pub mod english;
pub mod text;
pub mod types;

#[cfg(target_os = "macos")]
pub mod macos;

pub use types::{Language, SpellCheckResult, SpellError};

/// seam 选出的 adapter。选中它不启动 Cocoa——只有真正调用 macOS
/// adapter 的检查函数才会触碰系统检查器。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    /// 内置英文词典 adapter：所有平台的英文，以及没有原生 CJK
    /// 检查器平台上混在 CJK 里的英文单词。
    EnglishDictionary,
    /// macOS 原生 adapter：CJK 整段检查。仅 macOS 变体存在。
    #[cfg(target_os = "macos")]
    Native,
}

/// 按语言选择 adapter。纯函数，不触碰 Cocoa，因此可在任何平台上
/// 直接测试路由决策。
pub fn select_adapter(language: Language) -> Adapter {
    if text::is_english(language.code()) {
        return Adapter::EnglishDictionary;
    }
    match language {
        Language::En => Adapter::EnglishDictionary,
        #[cfg(target_os = "macos")]
        Language::ZhCn | Language::Ja => Adapter::Native,
        #[cfg(not(target_os = "macos"))]
        Language::ZhCn | Language::Ja => Adapter::EnglishDictionary,
    }
}

/// 检查 `text` 在给定语言代码下的拼写。
///
/// 这是同步的、与平台无关的入口。seam 先选 adapter，再把待检查文本
/// 按 CJK 边界切开：英文 adapter 只拿到非 CJK 片段，并把局部偏移
/// 回基到原文；macOS 上 CJK 交给原生 adapter，UTF-16 → UTF-8 的
/// 偏移映射由 `text` 模块提供。
pub fn check_spelling(text: &str, lang: &str) -> SpellCheckResult {
    let language = Language::from_code(lang);
    let errors = match select_adapter(language) {
        Adapter::EnglishDictionary => {
            let mut errors = Vec::new();
            for (offset, segment) in text::non_cjk_segments(text) {
                let mut segment_errors = english::check(segment);
                text::rebase_errors(&mut segment_errors, offset);
                errors.extend(segment_errors);
            }
            errors
        }
        #[cfg(target_os = "macos")]
        Adapter::Native => macos::check_with_nsspellchecker(text, language.code()),
    };

    SpellCheckResult {
        errors,
        language: language.code().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_spelling_empty() {
        let r = check_spelling("", "en");
        assert!(r.errors.is_empty());
    }

    #[test]
    fn test_check_spelling_english_detects_typo() {
        let r = check_spelling("sel and world", "en");
        assert!(r.errors.iter().any(|e| e.word == "sel"));
        assert_eq!(r.language, "en");
    }

    #[test]
    fn adapter_selection_is_pure_and_routes_by_language() {
        // 只决策、不启动 Cocoa：zh-CN 走原生 adapter（macOS）或
        // 退回英文词典 adapter（其它平台），en 始终走英文词典。
        #[cfg(target_os = "macos")]
        assert_eq!(select_adapter(Language::ZhCn), Adapter::Native);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(select_adapter(Language::ZhCn), Adapter::EnglishDictionary);
        assert_eq!(select_adapter(Language::En), Adapter::EnglishDictionary);
        assert_eq!(select_adapter(Language::Ja), select_adapter(Language::ZhCn));
        assert_eq!(check_spelling("", "zh-CN").language, "zh-CN");
    }

    #[test]
    fn english_adapter_rebases_offsets_across_cjk_segments() {
        // 长中文段后紧跟拼错英文词：seam 的分段保证词仍被检出，
        // 且偏移相对整段原文（6 字节之后）。
        let r = check_spelling("中文sel", "en");
        let sel = r.errors.iter().find(|e| e.word == "sel").expect("sel detected");
        assert_eq!((sel.start, sel.end), (6, 9));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn cjk_language_on_other_platforms_keeps_language_code() {
        let r = check_spelling("你好世界", "zh-CN");
        assert!(r.errors.is_empty());
        assert_eq!(r.language, "zh-CN");
    }
}
