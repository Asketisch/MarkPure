//! 行内文本与属性构建器（`==highlight==`、`[[wikilink]]`、`#tag` 与图片属性解析）。

use super::*;
use crate::table::CellAlign;
use pulldown_cmark::{Alignment, BlockQuoteKind, HeadingLevel, Options};
use regex::Regex;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub(super) fn md_options() -> Options {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_MATH);
    opts.insert(Options::ENABLE_GFM);
    opts.insert(Options::ENABLE_SUPERSCRIPT);
    opts.insert(Options::ENABLE_SUBSCRIPT);
    opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    opts
}

pub(super) fn hash_slice(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

pub(super) fn map_align(a: Alignment) -> CellAlign {
    match a {
        Alignment::Left => CellAlign::Left,
        Alignment::Center => CellAlign::Center,
        Alignment::Right => CellAlign::Right,
        Alignment::None => CellAlign::None,
    }
}

pub(super) fn map_callout(k: BlockQuoteKind) -> CalloutKind {
    match k {
        BlockQuoteKind::Note => CalloutKind::Note,
        BlockQuoteKind::Tip => CalloutKind::Tip,
        BlockQuoteKind::Important => CalloutKind::Important,
        BlockQuoteKind::Warning => CalloutKind::Warning,
        BlockQuoteKind::Caution => CalloutKind::Caution,
    }
}

pub(super) fn level_u8(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// 解析图片尾随的扩展属性 `{width=300 align=center}`。
pub fn parse_image_attrs(tail: &str) -> (Option<f32>, ImageAlign, usize) {
    if !tail.starts_with('{') {
        return (None, ImageAlign::Inline, 0);
    }
    let Some(end) = tail.find('}') else {
        return (None, ImageAlign::Inline, 0);
    };
    let inner = &tail[1..end];
    let mut width = None;
    let mut align = ImageAlign::Inline;
    for part in inner.split_whitespace() {
        if let Some(w) = part.strip_prefix("width=") {
            width = w.trim_end_matches("px").parse::<f32>().ok();
        } else if let Some(a) = part.strip_prefix("align=") {
            align = match a {
                "left" => ImageAlign::Left,
                "center" => ImageAlign::Center,
                "right" => ImageAlign::Right,
                _ => ImageAlign::Inline,
            };
        }
    }
    (width, align, end + 1)
}

#[derive(Default)]
pub(super) struct InlineBuilder {
    pub(super) content: InlineContent,
    pub(super) style: InlineStyle,
    pub(super) extra: InlineExtra,
}

impl InlineBuilder {
    pub(super) fn new(source_base: usize) -> Self {
        Self {
            content: InlineContent {
                source_base,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub(super) fn push_mapped(&mut self, text: &str, abs_source_start: usize) {
        if !self.style.code && !self.style.math && text.contains("==") {
            let mut cursor = 0usize;
            while let Some(rel_open) = text[cursor..].find("==") {
                let open = cursor + rel_open;
                let after_open = open + 2;
                if let Some(rel_close) = text[after_open..].find("==") {
                    if rel_close > 0 {
                        let close = after_open + rel_close;
                        if open > cursor {
                            self.push_mapped_raw(&text[cursor..open], abs_source_start + cursor);
                        }
                        let prev = self.style;
                        self.style.highlight = true;
                        self.push_mapped_raw(&text[after_open..close], abs_source_start + after_open);
                        self.style = prev;
                        cursor = close + 2;
                        continue;
                    }
                }
                break;
            }
            if cursor < text.len() {
                self.push_mapped_raw(&text[cursor..], abs_source_start + cursor);
            }
            return;
        }
        self.push_mapped_raw(text, abs_source_start);
    }

    pub(super) fn push_mapped_raw(&mut self, text: &str, abs_source_start: usize) {
        let t0 = self.content.text.len();
        self.content.text.push_str(text);
        let t1 = self.content.text.len();
        self.content.map.push(
            t0,
            abs_source_start.saturating_sub(self.content.source_base),
            text.len(),
        );
        self.content.runs.push(InlineRun {
            byte_range: t0..t1,
            style: self.style,
            extra: self.extra.clone(),
        });
    }

    /// 光标模式下清空已积累的行内内容，保留 source_base。
    pub(super) fn clear_content(&mut self) {
        let source_base = self.content.source_base;
        self.content = InlineContent { source_base, ..Default::default() };
    }

    /// 光标模式下发射一段原文，带 marker / preedit 样式；复用同一
    /// 个 builder 的 SourceMap 与 run 构造。
    pub(super) fn push_revealed_segment(
        &mut self,
        text: &str,
        abs_source_start: usize,
        marker: bool,
        preedit: bool,
    ) {
        let prev = self.style;
        self.style = InlineStyle { marker, preedit, ..Default::default() };
        self.push_mapped_raw(text, abs_source_start);
        self.style = prev;
    }

    pub(super) fn push_generated(
        &mut self,
        text: &str,
        abs_source_anchor: usize,
        style: InlineStyle,
        extra: InlineExtra,
    ) {
        let t0 = self.content.text.len();
        self.content.text.push_str(text);
        let t1 = self.content.text.len();
        self.content
            .map
            .push(t0, abs_source_anchor.saturating_sub(self.content.source_base), 0);
        self.content.runs.push(InlineRun {
            byte_range: t0..t1,
            style,
            extra,
        });
    }

    fn post_process_extensions(&mut self) {
        let text = self.content.text.clone();
        let wiki_re = Regex::new(r"\[\[([^\]|]+)(?:\|[^\]]+)?\]\]").unwrap();
        let tag_re = Regex::new(r"#(\p{Alphabetic}[\p{Alphabetic}\p{N}_/-]*)").unwrap();

        for m in wiki_re.captures_iter(&text) {
            if let (Some(full), Some(target)) = (m.get(0), m.get(1)) {
                self.content.runs.push(InlineRun {
                    byte_range: full.start()..full.end(),
                    style: self.style,
                    extra: InlineExtra::WikiLink {
                        target: target.as_str().to_string(),
                    },
                });
            }
        }
        for m in tag_re.captures_iter(&text) {
            if let (Some(full), Some(name)) = (m.get(0), m.get(1)) {
                let prev_ok = full.start() == 0
                    || text[..full.start()]
                        .chars()
                        .next_back()
                        .is_some_and(|c| !c.is_alphanumeric() && c != '#');
                if prev_ok {
                    self.content.runs.push(InlineRun {
                        byte_range: full.start()..full.end(),
                        style: self.style,
                        extra: InlineExtra::Tag {
                            name: name.as_str().to_string(),
                        },
                    });
                }
            }
        }
    }

    pub(super) fn finish(mut self) -> InlineContent {
        self.post_process_extensions();
        self.content
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn parses_frontmatter_math_callout_table_and_attrs() {
        let md = "---\ntitle: Demo\n---\n\n# Hello\n\n> [!NOTE]\n> Callout body\n\n$$\nx^2 + y^2 = z^2\n$$\n\n![pic](a.png){width=300 align=center}\n\n[[Page]] #标签\n";
        let doc = parse_document(md, false);
        assert!(matches!(doc.blocks.first(), Some(MdBlock::Frontmatter { .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Heading { level: 1, .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::BlockQuote { kind: Some(CalloutKind::Note), .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::MathBlock { .. })));
        let has_wiki_and_tag = doc.blocks.iter().any(|b| {
            if let MdBlock::Paragraph(c) = b {
                c.runs.iter().any(|r| matches!(r.extra, InlineExtra::WikiLink { .. }))
                    && c.runs.iter().any(|r| matches!(r.extra, InlineExtra::Tag { .. }))
            } else {
                false
            }
        });
        assert!(has_wiki_and_tag);
    }

    #[test]
    fn parses_tight_and_loose_task_lists_and_highlight() {
        let md = "- [x] `gpui` + ==高亮== $E = mc^2$\n- [ ] 待办 **加粗**\n  - 子列表项\n\n分隔段落\n\n* [x] 松散任务\n\n* [ ] 第二项\n";
        let doc = parse_document(md, false);
        let lists: Vec<&Vec<ListItemBlock>> = doc
            .blocks
            .iter()
            .filter_map(|b| match b {
                MdBlock::List { items, .. } => Some(items),
                _ => None,
            })
            .collect();
        assert_eq!(lists.len(), 2);
        assert_eq!(lists[0].len(), 2);
        assert_eq!(lists[0][0].checked, Some(true));
        assert!(!lists[0][0].blocks.is_empty());
        if let MdBlock::Paragraph(c) = &lists[0][0].blocks[0] {
            assert!(c.text.contains("gpui"));
            assert!(c.text.contains("高亮"));
            assert!(c.runs.iter().any(|r| r.style.highlight));
        } else {
            panic!("expected paragraph inside tight list item");
        }
        assert_eq!(lists[0][1].blocks.len(), 2); // paragraph + nested list
        assert_eq!(lists[1][0].checked, Some(true));
        assert!(!lists[1][0].blocks.is_empty());
    }
}
