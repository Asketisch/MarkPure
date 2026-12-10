//! 文档编辑操作、多区域事务应用、正则查找与词数统计。

use super::Document;
use regex::RegexBuilder;
use ropey::Rope;

/// 以字符偏移表示的单次替换编辑。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start_char: usize,
    pub end_char: usize,
    pub replacement: String,
}

impl TextEdit {
    pub fn new(start_char: usize, end_char: usize, replacement: impl Into<String>) -> Self {
        Self {
            start_char,
            end_char,
            replacement: replacement.into(),
        }
    }
}

/// 一次编辑应用后的摘要，用于更新选区和增量偏移。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditDelta {
    pub min_start_char: usize,
    pub char_delta: isize,
    pub revision: u64,
}

impl Document {
    /// 在字符位置插入文本。
    pub fn insert(&mut self, char_idx: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let pos = char_idx.min(self.rope.len_chars());
        let normalized = if text.contains("\r\n") {
            std::borrow::Cow::Owned(text.replace("\r\n", "\n"))
        } else {
            std::borrow::Cow::Borrowed(text)
        };
        self.rope.insert(pos, &normalized);
        self.record_change(pos);
    }

    /// 移除一段字符。
    pub fn remove(&mut self, start: usize, end: usize) {
        let len = self.rope.len_chars();
        let start = start.min(len);
        let end = end.min(len);
        if start >= end {
            return;
        }
        self.rope.remove(start..end);
        self.record_change(start);
    }

    /// 用新文本替换一段字符范围；越界截断，空操作不置脏。
    pub fn replace(&mut self, from: usize, to: usize, text: &str) {
        let len = self.rope.len_chars();
        if len == 0 {
            if !text.is_empty() && from == 0 {
                self.insert(0, text);
            }
            return;
        }
        let from = from.min(len);
        let end = to.min(len).max(from);
        if from == end && text.is_empty() {
            return;
        }
        if end > from {
            self.rope.remove(from..end);
        }
        if !text.is_empty() {
            let normalized = if text.contains("\r\n") {
                std::borrow::Cow::Owned(text.replace("\r\n", "\n"))
            } else {
                std::borrow::Cow::Borrowed(text)
            };
            self.rope.insert(from, &normalized);
        }
        self.record_change(from);
    }

    /// 倒序应用一组互不重叠（或已按位置处理）的编辑，返回最新版本号与变化摘要。
    pub fn apply_edits(&mut self, edits: &[TextEdit]) -> Option<EditDelta> {
        if edits.is_empty() {
            return None;
        }
        let mut sorted: Vec<&TextEdit> = edits.iter().collect();
        sorted.sort_by_key(|a| std::cmp::Reverse(a.start_char));

        let mut min_start = usize::MAX;
        let mut char_delta: isize = 0;
        let mut any_changed = false;

        for edit in sorted {
            let len = self.rope.len_chars();
            let start = edit.start_char.min(len);
            let end = edit.end_char.min(len).max(start);
            let normalized = if edit.replacement.contains("\r\n") {
                std::borrow::Cow::Owned(edit.replacement.replace("\r\n", "\n"))
            } else {
                std::borrow::Cow::Borrowed(edit.replacement.as_str())
            };
            if start == end && normalized.is_empty() {
                continue;
            }
            any_changed = true;
            min_start = min_start.min(start);
            let removed = (end - start) as isize;
            let inserted = normalized.chars().count() as isize;
            char_delta += inserted - removed;
            if end > start {
                self.rope.remove(start..end);
            }
            if !normalized.is_empty() {
                self.rope.insert(start, &normalized);
            }
        }

        if !any_changed {
            return None;
        }
        self.record_change(min_start);
        Some(EditDelta {
            min_start_char: min_start,
            char_delta,
            revision: self.revision(),
        })
    }

    /// 替换整个文档内容。
    pub fn set_content(&mut self, content: &str) {
        let normalized = if content.contains("\r\n") {
            content.replace("\r\n", "\n")
        } else {
            content.to_string()
        };
        self.rope = Rope::from(normalized);
        self.record_change(0);
    }

    /// 在文档中搜索模式，返回 `(from_char, to_char)` 字符位置。
    pub fn search(
        &self,
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
        use_regex: bool,
    ) -> Vec<(usize, usize)> {
        self.try_search(query, case_sensitive, whole_word, use_regex)
            .unwrap_or_default()
    }

    /// 搜索并返回格式错误详情。
    pub fn try_search(
        &self,
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
        use_regex: bool,
    ) -> Result<Vec<(usize, usize)>, String> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let text = self.text_normalized();
        let mut pattern = if use_regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        if whole_word {
            pattern = format!(r"\b{}\b", pattern);
        }
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!case_sensitive)
            .size_limit(8 * 1024 * 1024)
            .dfa_size_limit(8 * 1024 * 1024)
            .build()
            .map_err(|e| format!("invalid search pattern: {e}"))?;

        let mut matches = Vec::new();
        for m in re.find_iter(&text) {
            let char_start = self.rope.byte_to_char(m.start());
            let char_end = self.rope.byte_to_char(m.end());
            matches.push((char_start, char_end));
        }
        Ok(matches)
    }

    /// 统计字数（非中日韩：按空格分词；中日韩：逐字计数）。
    pub fn word_count(&self) -> usize {
        let mut count = 0usize;
        let mut in_word = false;
        for ch in self.rope.chars() {
            if ch.is_whitespace() {
                in_word = false;
            } else if is_cjk_char(ch) {
                count += 1;
                in_word = false;
            } else if !in_word {
                count += 1;
                in_word = true;
            }
        }
        count
    }

    /// 统计字符数（不含空白）。
    pub fn character_count(&self) -> usize {
        self.rope.chars().filter(|c| !c.is_whitespace()).count()
    }
}

pub(crate) fn is_cjk_char(c: char) -> bool {
    matches!(
        c,
        '\u{2E80}'..='\u{2FFF}'
            | '\u{3040}'..='\u{30FF}'
            | '\u{3130}'..='\u{318F}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FF66}'..='\u{FF9D}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Encoding;

    #[test]
    fn replace_noop_keeps_clean() {
        let mut doc = Document::new();
        doc.set_content("hello");
        doc.mark_saved();
        let rev = doc.revision();
        doc.replace(5, 5, "");
        assert!(!doc.is_dirty());
        assert_eq!(doc.revision(), rev);
        doc.replace(100, 200, "");
        assert!(!doc.is_dirty());
        doc.replace(0, 0, "x");
        assert!(doc.is_dirty());
        assert_eq!(doc.revision(), rev + 1);
    }

    #[test]
    fn apply_edits_and_unchanged_prefix() {
        let mut doc = Document::from_content("alpha beta gamma", None, Encoding::Utf8);
        let r0 = doc.revision();
        let delta = doc
            .apply_edits(&[
                TextEdit::new(0, 5, "ALPHA"),
                TextEdit::new(11, 16, "GAMMA!"),
            ])
            .expect("should apply");
        assert_eq!(doc.text_normalized(), "ALPHA beta GAMMA!");
        assert_eq!(delta.char_delta, 1);
        assert_eq!(doc.unchanged_chars_since(r0), 0);

        let r1 = doc.revision();
        doc.insert(17, " end");
        assert_eq!(doc.unchanged_chars_since(r1), 17);
    }

    #[test]
    fn word_count_cjk_ascii_and_spaces() {
        let mut doc = Document::new();
        doc.set_content("hello world");
        assert_eq!(doc.word_count(), 2);
        doc.set_content("你好世界");
        assert_eq!(doc.word_count(), 4);
        doc.set_content("你好\u{3000}世界");
        assert_eq!(doc.word_count(), 4);
        doc.set_content("café naïve");
        assert_eq!(doc.word_count(), 2);
    }
}
