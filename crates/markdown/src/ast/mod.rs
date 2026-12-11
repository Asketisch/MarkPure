//! 面向纯 Rust 所见即所得排版的 Markdown 文档结构树。

mod caret;
pub mod inline;
pub mod parse;

use crate::sourcemap::SourceMap;
use crate::table::CellAlign;
use std::ops::Range;

pub use inline::parse_image_attrs;
pub use caret::verbatim_inline;
pub use parse::parse_document;

/// 光标感知模式。同一套 `md_options`、同一个 builder；caret 只决定
/// 是否在事件流里收集邻近区间并展开语法标记。reveal 模块通过它
/// 请求光标附近的 marker，不再自行解析源码。
pub fn parse_document_with_caret(
    src: &str,
    soft_breaks: bool,
    caret: Option<usize>,
    ime_preedit: Option<&str>,
) -> MarkdownDoc {
    parse::parse_document_impl(src, soft_breaks, caret, ime_preedit)
}

/// 对局部文本范围执行快速增量解析，供单块编辑时局部刷新。
pub fn reparse_range(block_src: &str, soft_breaks: bool) -> Vec<MdBlock> {
    parse_document(block_src, soft_breaks).blocks
}

/// 图片占位符（在 `InlineContent::text` 中占一个 Unicode 对象替换符）。
pub const IMAGE_PLACEHOLDER: char = '\u{FFFC}';

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ImageAlign {
    #[default]
    Inline,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InlineImage {
    pub url: String,
    pub alt: String,
    pub width: Option<f32>,
    pub align: ImageAlign,
    pub source_range: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub highlight: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub math: bool,
    pub marker: bool,
    pub preedit: bool,
    /// 段落内的软换行符号：`soft_breaks=false` 时排版层画成可见的 `↵`
    /// （弱化色），`true` 时画成真实折行。旧实现两种情况都渲染成空格，
    /// 换行在所见即所得里完全不可见。
    pub soft_break: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub enum InlineExtra {
    #[default]
    None,
    Link { url: String },
    WikiLink { target: String },
    Tag { name: String },
    FootnoteRef { label: String, number: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InlineRun {
    pub byte_range: Range<usize>,
    pub style: InlineStyle,
    pub extra: InlineExtra,
}

/// 带格式区间、图片与原文对照的行内文本块。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InlineContent {
    pub text: String,
    pub runs: Vec<InlineRun>,
    pub images: Vec<InlineImage>,
    pub map: SourceMap,
    /// 本块原文起点相对整个文档的字节偏移。
    pub source_base: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItemBlock {
    pub checked: Option<bool>,
    pub task_marker_byte: Option<usize>,
    pub blocks: Vec<MdBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCellContent {
    pub content: InlineContent,
    pub source_range: Range<usize>,
}

/// 顶层 / 容器 Markdown 块节点。
#[derive(Debug, Clone, PartialEq)]
pub enum MdBlock {
    Frontmatter {
        raw: String,
        summary: String,
        range: Range<usize>,
    },
    Paragraph(InlineContent),
    Heading {
        level: u8,
        id: Option<String>,
        content: InlineContent,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
        fence_range: Range<usize>,
        body_range: Range<usize>,
        is_mermaid: bool,
    },
    MathBlock {
        tex: String,
        range: Range<usize>,
    },
    BlockQuote {
        kind: Option<CalloutKind>,
        blocks: Vec<MdBlock>,
    },
    List {
        ordered_start: Option<u64>,
        items: Vec<ListItemBlock>,
    },
    Table {
        alignments: Vec<CellAlign>,
        headers: Vec<TableCellContent>,
        rows: Vec<Vec<TableCellContent>>,
        range: Range<usize>,
    },
    FootnoteDef {
        label: String,
        number: usize,
        blocks: Vec<MdBlock>,
        range: Range<usize>,
    },
    ThematicBreak(Range<usize>),
    TocPlaceholder(Range<usize>),
    HtmlBlock {
        raw: String,
        range: Range<usize>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafKind {
    Prose,
    Heading,
    Code,
    Math,
    Table,
    Rule,
    Html,
    Frontmatter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafRange {
    pub range: Range<usize>,
    pub block_index: usize,
    pub kind: LeafKind,
}

/// 完整解析后的文档，供 `mp_typeset` 增量缓存排版与实时编辑使用。
#[derive(Debug, Clone, Default)]
pub struct MarkdownDoc {
    pub blocks: Vec<MdBlock>,
    pub ranges: Vec<Range<usize>>,
    pub hashes: Vec<u64>,
    pub start_lines: Vec<usize>,
    pub leaves: Vec<LeafRange>,
    pub len_bytes: usize,
    pub has_link_defs: bool,
    pub has_toc: bool,
}
