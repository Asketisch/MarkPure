//! 文档核心模型：`Rope` 缓冲、编码/行尾检测、版本号与坐标换算。

pub mod edits;

use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::path::PathBuf;

pub use edits::{EditDelta, TextEdit};

/// 换行符风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn as_str(&self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
        }
    }

    pub fn detect(text: &str) -> Self {
        if text.contains("\r\n") {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        }
    }

    /// 从配置或字符串解析行尾风格，未知值默认回退 LF。
    pub fn from_label(label: &str) -> Self {
        match label {
            "crlf" | "\r\n" => LineEnding::Crlf,
            _ => LineEnding::Lf,
        }
    }
}

/// 文件编码。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Gbk,
    ShiftJis,
    Big5,
    Other(String),
}

impl Encoding {
    pub fn label(&self) -> &str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 BOM",
            Encoding::Gbk => "GBK",
            Encoding::ShiftJis => "Shift_JIS",
            Encoding::Big5 => "Big5",
            Encoding::Other(s) => s.as_str(),
        }
    }

    /// 从标签字符串解析编码，未知标签退化为 `Encoding::Other`。
    pub fn from_label(label: &str) -> Self {
        match label.trim() {
            "UTF-8" => Encoding::Utf8,
            "UTF-8 BOM" => Encoding::Utf8Bom,
            "GBK" => Encoding::Gbk,
            "Shift_JIS" => Encoding::ShiftJis,
            "Big5" => Encoding::Big5,
            "" => Encoding::Utf8,
            other => Encoding::Other(other.to_string()),
        }
    }

    /// 是否属于 UTF-8 家族（含带 BOM 的变体）。
    pub fn is_utf8(&self) -> bool {
        matches!(self, Encoding::Utf8 | Encoding::Utf8Bom)
    }
}

/// 单个打开的文档：以 `ropey::Rope` 为唯一数据源，并追踪版本漂移。
#[derive(Debug, Clone)]
pub struct Document {
    rope: Rope,
    path: Option<PathBuf>,
    dirty: bool,
    line_ending: LineEnding,
    encoding: Encoding,
    /// 每次内容变更单调递增的版本号。
    revision: u64,
    /// 最近几次版本对应的未变前缀字符数，供增量排版定位最小脏区。
    change_log: Vec<(u64, usize)>,
    /// 词数缓存 `(计算时的修订号, 词数)`：状态栏每帧都读，按修订号记忆后
    /// 每次编辑只数一遍。
    word_count_cache: Cell<Option<(u64, usize)>>,
}

const MAX_CHANGE_LOG: usize = 64;

impl Document {
    /// 创建新的空文档。
    pub fn new() -> Self {
        Self {
            rope: Rope::new(),
            path: None,
            dirty: false,
            line_ending: LineEnding::Lf,
            encoding: Encoding::Utf8,
            revision: 0,
            change_log: Vec::new(),
            word_count_cache: Cell::new(None),
        }
    }

    /// 从文本内容创建文档，含编码与换行符检测。
    pub fn from_content(content: &str, path: Option<PathBuf>, encoding: Encoding) -> Self {
        let line_ending = LineEnding::detect(content);
        Self::from_content_with_format(content, path, encoding, line_ending)
    }

    /// 从文本内容创建文档，显式指定编码与行尾风格。
    pub fn from_content_with_format(
        content: &str,
        path: Option<PathBuf>,
        encoding: Encoding,
        line_ending: LineEnding,
    ) -> Self {
        let normalized = if content.contains("\r\n") {
            content.replace("\r\n", "\n")
        } else {
            content.to_string()
        };
        Self {
            rope: Rope::from(normalized),
            path,
            dirty: false,
            line_ending,
            encoding,
            revision: 0,
            change_log: Vec::new(),
            word_count_cache: Cell::new(None),
        }
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 记录一次在 `prefix_chars` 之后发生的修改。
    pub(crate) fn record_change(&mut self, prefix_chars: usize) {
        self.revision = self.revision.saturating_add(1);
        self.word_count_cache = Cell::new(None);
        self.dirty = true;
        if self.change_log.len() >= MAX_CHANGE_LOG {
            self.change_log.remove(0);
        }
        self.change_log.push((self.revision, prefix_chars));
    }

    /// 查询自 `since_revision` 以来未发生修改的前缀字符数；若日志已滑出窗口返回 `0`。
    pub fn unchanged_chars_since(&self, since_revision: u64) -> usize {
        if since_revision >= self.revision {
            return self.rope.len_chars();
        }
        let Some(&(oldest_rev, _)) = self.change_log.first() else {
            return 0;
        };
        if since_revision + 1 < oldest_rev {
            return 0;
        }
        self.change_log
            .iter()
            .filter(|(rev, _)| *rev > since_revision)
            .map(|(_, prefix)| *prefix)
            .min()
            .unwrap_or(self.rope.len_chars())
    }

    /// 以原换行符风格返回全文内容。
    pub fn text(&self) -> String {
        let text = self.rope.to_string();
        if self.line_ending == LineEnding::Crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    }

    /// 返回仅 LF 的文本（供 Markdown 处理）。
    pub fn text_normalized(&self) -> String {
        self.rope.to_string()
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    pub fn char_to_byte(&self, char_idx: usize) -> usize {
        self.rope.char_to_byte(char_idx.min(self.rope.len_chars()))
    }

    pub fn byte_to_char(&self, byte_idx: usize) -> usize {
        self.rope.byte_to_char(byte_idx.min(self.rope.len_bytes()))
    }

    pub fn char_to_utf16(&self, char_idx: usize) -> usize {
        self.rope.char_to_utf16_cu(char_idx.min(self.rope.len_chars()))
    }

    pub fn utf16_to_char(&self, utf16_idx: usize) -> usize {
        self.rope.utf16_cu_to_char(utf16_idx.min(self.rope.len_utf16_cu()))
    }

    pub fn byte_to_line(&self, byte_idx: usize) -> usize {
        self.rope.byte_to_line(byte_idx.min(self.rope.len_bytes()))
    }

    pub fn line_to_byte(&self, line_idx: usize) -> usize {
        self.rope.line_to_byte(line_idx.min(self.rope.len_lines()))
    }

    pub fn line_to_char(&self, line_idx: usize) -> usize {
        self.rope.line_to_char(line_idx.min(self.rope.len_lines()))
    }

    pub fn char_to_line(&self, char_idx: usize) -> usize {
        self.rope.char_to_line(char_idx.min(self.rope.len_chars()))
    }

    /// 获取不含行尾换行符的指定行内容。
    pub fn line_text(&self, line_idx: usize) -> String {
        if line_idx >= self.rope.len_lines() {
            return String::new();
        }
        let s = self.rope.line(line_idx).to_string();
        s.trim_end_matches(['\r', '\n']).to_string()
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    pub fn file_name(&self) -> &str {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.line_ending = line_ending;
    }

    pub fn encoding(&self) -> Encoding {
        self.encoding.clone()
    }

    pub fn set_encoding(&mut self, encoding: Encoding) {
        self.encoding = encoding;
    }

    /// 用给定的 `Rope` 快照替换当前缓冲（用于撤销树分支切换），保留路径与格式元数据。
    pub fn restore_rope(&mut self, rope: Rope) {
        self.rope = rope;
        self.record_change(0);
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}
