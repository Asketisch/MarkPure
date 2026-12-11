//! macOS `NSSpellChecker` adapter。
//!
//! 本模块仅在 macOS 上编译，坐在 [`crate::check_spelling`] 这道 seam
//! 后面。它封装系统 `NSSpellChecker`，提供中日韩原生拼写检查，
//! **零**内置字典开销（字典属于 macOS 本身的一部分，由操作系统
//! 懒加载，体积达数百 MB）。Cocoa 主线程约束完全留在本 adapter
//! 内部：seam 的调用方不需要感知它。
//!
//! ## 线程模型
//!
//! `NSSpellChecker::sharedSpellChecker()` 文档声明可在主线程之外
//! 调用，但 `setLanguage:`、`checkString:` 等下游调用并未声明为
//! 线程安全。本 adapter 在入口自检：不在主线程时直接返回空结果，
//! 而不是把未受支持的调用交给 Cocoa。

use crate::text::build_utf16_to_utf8_map;
use crate::types::SpellError;
use objc2::rc::Retained;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::{is_main_thread, NSRange, NSString, NSTextCheckingType};

/// 用系统 `NSSpellChecker` 检查 `text`，返回每条错拼错误及至多
/// 5 条建议。
///
/// `lang` 是 BCP-47 标签（如 `"zh-CN"`、`"ja"`）；若
/// `NSSpellChecker::setLanguage:` 无法识别该标签则返回 `false`
/// ——此时我们记录到 stderr 并回退到用户的默认语言，而不是硬性
/// 报错（用户仍会得到*某个*检查器，只是不一定是他们要求的那个）。
pub fn check_with_nsspellchecker(text: &str, lang: &str) -> Vec<SpellError> {
    if text.is_empty() {
        return Vec::new();
    }
    // 主线程约束属于 adapter 的实现细节，绝不向 seam 的调用方泄漏。
    if !is_main_thread() {
        eprintln!("spellcheck: NSSpellChecker adapter requires the main thread; skipping");
        return Vec::new();
    }
    check_text(text, lang)
}

/// 用系统 `NSSpellChecker` 检查**整段**文本。
fn check_text(text: &str, lang: &str) -> Vec<SpellError> {
    if text.is_empty() {
        return Vec::new();
    }

    // SAFETY: NSSpellChecker::sharedSpellChecker 是进程级单例的
    // 规范访问器；objc2 返回 +1 持有的句柄。
    let checker: Retained<NSSpellChecker> = unsafe { NSSpellChecker::sharedSpellChecker() };

    // SAFETY: setLanguage: 文档声明接受任意 BCP-47 字符串，无法
    // 识别时返回 false。我们不把失败作为错误呈现——系统会回退到
    // 用户的默认语言，这是不受支持标签下最友好的结果。
    let lang_ns = NSString::from_str(lang);
    let _ok = unsafe { checker.setLanguage(&lang_ns) };

    let text_ns = NSString::from_str(text);
    let total_units = text_ns.length();
    let full_range = NSRange { location: 0, length: total_units };

    // 批量检查整个字符串。我们只传 Spelling 类型，避免输出流中
    // 出现虚假的语法 / 智能引号 / 日期检测命中。
    //
    // `inSpellDocumentWithTag: 0` 表示「不将本次调用作为
    // 长期文档会话的一部分跟踪」——我们用 0，因为每条
    // 检查请求都是无状态的。
    let results: Retained<objc2_foundation::NSArray<objc2_foundation::NSTextCheckingResult>> = unsafe {
        checker.checkString_range_types_options_inSpellDocumentWithTag_orthography_wordCount(
            &text_ns,
            full_range,
            NSTextCheckingType::Spelling.bits(),
            None,
            0,
            None,
            std::ptr::null_mut(),
        )
    };

    let count = results.count();
    if count == 0 {
        return Vec::new();
    }

    // UTF-16 → UTF-8 偏移映射由 seam 的 text 模块拥有；adapter
    // 只把 NSRange 的单元偏移换算成 SpellError 的 UTF-8 字节偏移。
    let utf16_to_utf8 = build_utf16_to_utf8_map(text);

    let mut errors = Vec::with_capacity(count);
    for i in 0..count {
        let result = unsafe { results.objectAtIndex(i) };
        let range = unsafe { result.range() };

        let start_u16 = range.location as usize;
        let end_u16 = start_u16 + range.length as usize;
        let Some(&start_byte) = utf16_to_utf8.get(start_u16) else {
            continue;
        };
        let Some(&end_byte) = utf16_to_utf8.get(end_u16) else {
            continue;
        };
        if start_byte >= text.len() || end_byte > text.len() || start_byte >= end_byte {
            continue;
        }
        let word = match text.get(start_byte..end_byte) {
            Some(w) => w.to_string(),
            None => continue,
        };

        // 建议是每条错拼的第二次 NSSpellChecker 调用——批量
        // checkString: 不会内联返回它们。操作系统会缓存逐词查询，
        // 因此对典型文档规模而言摊还成本很小。
        let suggestions = unsafe {
            checker
                .guessesForWordRange_inString_language_inSpellDocumentWithTag(
                    range, &text_ns, Some(&lang_ns), 0,
                )
                .map(|arr| {
                    let n = arr.count();
                    let mut out = Vec::with_capacity(n.min(5));
                    for j in 0..n.min(5) {
                        out.push(arr.objectAtIndex(j).to_string());
                    }
                    out
                })
                .unwrap_or_default()
        };

        errors.push(SpellError {
            word,
            start: start_byte,
            end: end_byte,
            suggestions,
        });
    }

    errors
}
