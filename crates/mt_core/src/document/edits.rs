//! 文档编辑操作、多区域事务应用、正则查找与词数统计。

use super::Document;
use regex::RegexBuilder;
use ropey::Rope;

/// 词的类别：空白、拉丁词字符、中日韩文字、其余标点符号。同类别的一串字符
/// 在按词移动时算一个单位；中日韩文字一个字一个单位。
fn word_kind(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if is_cjk_char(c) {
        2
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        3
    }
}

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
        if let Some((rev, count)) = self.word_count_cache.get()
            && rev == self.revision
        {
            return count;
        }
        let count = self.count_words();
        self.word_count_cache.set(Some((self.revision, count)));
        count
    }

    /// 遍历全文数词；结果由 [`Document::word_count`] 按修订号缓存。
    fn count_words(&self) -> usize {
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

    /// 光标向左移一个词后的位置：先跳过左侧空白，再跳过同类字符（一个拉丁词、
    /// 或一串标点）；中日韩文字逐字成词。
    pub fn prev_word_boundary(&self, char_idx: usize) -> usize {
        let rope = &self.rope;
        let mut i = char_idx.min(rope.len_chars());
        while i > 0 && rope.char(i - 1).is_whitespace() {
            i -= 1;
        }
        if i == 0 {
            return 0;
        }
        // 中日韩文字：一次一个字。
        if is_cjk_char(rope.char(i - 1)) {
            return i - 1;
        }
        let kind = word_kind(rope.char(i - 1));
        while i > 0 && word_kind(rope.char(i - 1)) == kind {
            i -= 1;
        }
        i
    }

    /// 光标向右移一个词后的位置。按 macOS 惯例落在下一个词的**末尾**：走完
    /// 当前这一串同类字符，跳过空白，再走完下一个词。
    pub fn next_word_boundary(&self, char_idx: usize) -> usize {
        let rope = &self.rope;
        let len = rope.len_chars();
        let mut i = char_idx.min(len);
        if i >= len {
            return len;
        }
        // 中日韩文字：一次一个字。
        if is_cjk_char(rope.char(i)) {
            return i + 1;
        }
        let kind = word_kind(rope.char(i));
        // 光标在一串字符上：走完这一串就停，相邻的词、标点各自算一步。
        if kind != 0 {
            while i < len && word_kind(rope.char(i)) == kind {
                i += 1;
            }
            return i;
        }
        // 光标在空白上：跳过空白，落到下一个词的末尾。
        while i < len && rope.char(i).is_whitespace() {
            i += 1;
        }
        if i >= len {
            return len;
        }
        if is_cjk_char(rope.char(i)) {
            return i + 1;
        }
        let kind = word_kind(rope.char(i));
        while i < len && word_kind(rope.char(i)) == kind {
            i += 1;
        }
        i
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

    /// 词数按修订号缓存：每条修改路径都必须让缓存失效，否则状态栏会停在
    /// 上一次的数字。
    #[test]
    fn word_count_follows_every_mutation_path() {
        let mut doc = Document::from_content("one two", None, Encoding::Utf8);
        assert_eq!(doc.word_count(), 2);
        doc.insert(7, " three");
        assert_eq!(doc.word_count(), 3);
        doc.replace(0, 3, "1");
        assert_eq!(doc.word_count(), 3);
        doc.remove(0, 2);
        assert_eq!(doc.word_count(), 2);
        doc.apply_edits(&[TextEdit::new(0, 1, "0 1")]).expect("should apply");
        assert_eq!(doc.word_count(), 3);
        doc.restore_rope(Rope::from("only"));
        assert_eq!(doc.word_count(), 1);
        doc.set_content("a b c d");
        assert_eq!(doc.word_count(), 4);
        // 克隆带着同一个修订号，缓存随克隆走。
        let clone = doc.clone();
        assert_eq!(clone.word_count(), 4);
    }

    /// Option/Alt + ←/→ 的落点：向左到词首，向右（macOS 惯例）到下一个词尾；
    /// 标点自成一串，中日韩文字逐字成词，越界不 panic。
    #[test]
    fn word_boundaries_follow_macos_convention() {
        let doc = Document::from_content("foo, bar", None, Encoding::Utf8);
        assert_eq!(doc.next_word_boundary(0), 3, "第一个词的词尾");
        assert_eq!(doc.next_word_boundary(3), 4, "标点单独一步");
        assert_eq!(doc.next_word_boundary(4), 8, "跳过空白到下一个词尾");
        assert_eq!(doc.next_word_boundary(8), 8, "文尾不再前进");
        assert_eq!(doc.next_word_boundary(99), 8, "越界按文尾处理");
        assert_eq!(doc.prev_word_boundary(8), 5, "上一个词首");
        assert_eq!(doc.prev_word_boundary(5), 3, "跳过空白到标点");
        assert_eq!(doc.prev_word_boundary(3), 0, "词首");
        assert_eq!(doc.prev_word_boundary(0), 0, "文首不再后退");

        let cjk = Document::from_content("你好 世界", None, Encoding::Utf8);
        assert_eq!(cjk.next_word_boundary(0), 1, "中日韩文字一次一个字");
        assert_eq!(cjk.next_word_boundary(2), 4, "跳过空白后仍是下一个字");
        assert_eq!(cjk.prev_word_boundary(4), 3);
        assert_eq!(cjk.prev_word_boundary(1), 0);

        let empty = Document::new();
        assert_eq!((empty.prev_word_boundary(0), empty.next_word_boundary(0)), (0, 0));
    }
}
