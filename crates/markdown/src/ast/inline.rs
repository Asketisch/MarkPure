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
    /// 跨 Text 事件挂起的词内定界符（`^` / `~`）：pulldown 配对失败会把
    /// `x^2^` 拆成 `"…x^2"` + `"^"` 两个 Text 事件，靠它跨事件摘除。
    pending_delim: Option<(u8, usize)>,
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
                self.push_mapped_tail(&text[cursor..], abs_source_start + cursor);
            }
            return;
        }
        self.push_mapped_tail(text, abs_source_start);
    }

    /// `push_mapped` 的收尾段：摘除词内 `^x^` / `~x~` 的定界符并挂上/下标
    /// 样式。pulldown-cmark 的 `^`、`~` 定界符不允许词内出现，这些形式留在
    /// Text 事件里——且配对失败的重扫会把 `x^2^` 拆成 `"…x^2"` + `"^"`
    /// 两个事件，所以闭配对可能跨事件，由 builder 的挂起状态完成。与
    /// `==` 的处理同一模式：不是第二套解析器，是展示文本上的标记补齐。
    fn push_mapped_tail(&mut self, text: &str, abs_source_start: usize) {
        if self.style.code || self.style.math {
            self.push_mapped_raw(text, abs_source_start);
            return;
        }
        let b = text.as_bytes();
        let is_delim_byte = |c: u8| c == b'^' || c == b'~';
        let content = |i: usize| i < b.len() && !b[i].is_ascii_whitespace() && !is_delim_byte(b[i]);

        // 1) 上一事件挂起的词内开定界符：本事件以同类定界符开头 → 跨事件闭配对。
        //    开定界符从未写入展示文本；闭定界符（本事件首字节）直接跳过。
        if let Some((delim, _abs)) = self.pending_delim.take() {
            if b.first() == Some(&delim)
                && self
                    .content
                    .text
                    .chars()
                    .next_back()
                    .is_some_and(|c| !c.is_whitespace())
            {
                let rest = &text[1..];
                if !rest.is_empty() {
                    self.push_mapped_tail(rest, abs_source_start + 1);
                }
                return;
            }
            // 不能闭配对：挂起的内容段保持已发出的样式（最坏是样式略宽）。
        }

        // 2) 本事件内线性扫描词内配对。
        let mut cursor = 0usize;
        let mut pending = 0usize;
        while cursor < b.len() {
            if !is_delim_byte(b[cursor]) {
                cursor += 1;
                continue;
            }
            let delim = b[cursor];
            // 词内开定界符：前一个字符是内容、后一个字符也是内容。
            if cursor == 0 || b[cursor - 1].is_ascii_whitespace() || !content(cursor + 1) {
                cursor += 1;
                continue;
            }
            let close = (cursor + 1..b.len()).find(|&k| b[k] == delim);
            match close {
                Some(close)
                    if close > cursor + 1
                        && content(close - 1)
                        && !(close + 1 < b.len() && b[close + 1] == delim) =>
                {
                    // 段内闭配对：前缀原文 → 内容（上/下标）→ 越过闭定界符。
                    if close > pending {
                        self.push_mapped_raw(&text[pending..cursor], abs_source_start + pending);
                    }
                    let prev = self.style;
                    if delim == b'^' {
                        self.style.superscript = true;
                    } else {
                        self.style.subscript = true;
                    }
                    self.push_mapped_raw(&text[cursor + 1..close], abs_source_start + cursor + 1);
                    self.style = prev;
                    cursor = close + 1;
                    pending = cursor;
                }
                _ if close.is_none() => {
                    // 段内无闭定界符：内容段先按上/下标样式发出，开定界符
                    // 挂起，等待下一事件以同类定界符开头时闭配对。
                    if cursor > pending {
                        self.push_mapped_raw(&text[pending..cursor], abs_source_start + pending);
                    }
                    let prev = self.style;
                    if delim == b'^' {
                        self.style.superscript = true;
                    } else {
                        self.style.subscript = true;
                    }
                    self.push_mapped_raw(&text[cursor + 1..], abs_source_start + cursor + 1);
                    self.style = prev;
                    self.pending_delim = Some((delim, abs_source_start + cursor));
                    cursor = b.len();
                    pending = b.len();
                }
                _ => cursor += 1,
            }
        }
        if pending < b.len() {
            self.push_mapped_raw(&text[pending..], abs_source_start + pending);
        }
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

    /// 词内 `^x^` / `~x~`（pulldown 定界符不认词内形式）：定界符从展示文本
    /// 中摘除，内容以上/下标 run 保留，SourceMap 指回原文区间。
    #[test]
    fn parses_intraword_superscript_and_subscript() {
        let doc = parse_document("H~2~O and x^2^\n", false);
        let MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("paragraph") };
        assert_eq!(c.text, "H2O and x2");
        let sub_src = c
            .runs
            .iter()
            .filter(|r| r.style.subscript && c.text.get(r.byte_range.clone()) == Some("2"))
            .next()
            .map(|r| c.map.source_of(r.byte_range.start));
        let sup_src = c
            .runs
            .iter()
            .filter(|r| r.style.superscript && c.text.get(r.byte_range.clone()) == Some("2"))
            .next()
            .map(|r| c.map.source_of(r.byte_range.start));
        assert_eq!(sub_src, Some(Some(2)), "下标 2 应指回源码字节 2（H~2~O 的 2）");
        assert_eq!(sup_src, Some(Some(12)), "上标 2 应指回源码字节 12（x^2^ 的 2）");

        // 词外形式（两侧空白）由 pulldown 处理：恰好各一个标记 run，文本同样摘除定界符。
        let doc = parse_document("H ~2~ O x ^2^ y\n", false);
        let MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("paragraph") };
        assert_eq!(c.text, "H 2 O x 2 y");
        assert_eq!(
            c.runs
                .iter()
                .filter(|r| {
                    c.text.get(r.byte_range.clone()) == Some("2")
                        && (r.style.subscript || r.style.superscript)
                })
                .count(),
            2,
            "词外形式恰好各一个标记 run"
        );

        // 行内代码 / 数学里的 `~`、`^` 不受影响。
        let doc = parse_document("`a~b~` 与 $x^{2}$\n", false);
        let MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("paragraph") };
        for r in &c.runs {
            if r.style.code || r.style.math {
                assert!(!r.style.superscript && !r.style.subscript, "code/math 不补标记");
            }
        }
    }

    /// 行间公式与同段文字按源码顺序排布；「只有公式」的段落不再留下
    /// 空幽灵段落。
    #[test]
    fn display_math_splits_paragraph_in_source_order() {
        // 前文 + 公式 + 后文 → 段落、公式、段落三块，顺序同源码。
        let doc = parse_document("abc $$x=1$$ def\n", false);
        let kinds: Vec<&str> = doc
            .blocks
            .iter()
            .map(|b| match b {
                MdBlock::Paragraph(_) => "para",
                MdBlock::MathBlock { .. } => "math",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, vec!["para", "math", "para"], "块顺序应与源码一致");
        let MdBlock::Paragraph(first) = &doc.blocks[0] else { panic!("first is paragraph") };
        assert_eq!(first.text, "abc ");
        let MdBlock::Paragraph(last) = &doc.blocks[2] else { panic!("last is paragraph") };
        assert_eq!(last.text, " def");

        // 只有公式 → 只挂公式块，无空幽灵段落。
        let doc = parse_document("$$x=1$$\n", false);
        assert_eq!(doc.blocks.len(), 1, "不应有幽灵段落: {:?}", doc.blocks);
        assert!(matches!(doc.blocks[0], MdBlock::MathBlock { .. }));

        // 「$$…$$ 后面的文字」同理：公式在前、文字在后。
        let doc = parse_document("$$x=1$$ 后面的文字\n", false);
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(doc.blocks[0], MdBlock::MathBlock { .. }));
        let MdBlock::Paragraph(p) = &doc.blocks[1] else { panic!("tail is paragraph") };
        assert_eq!(p.text, " 后面的文字");
        // 后段 SourceMap 指回原文（段落区间含公式，文字自身的 map 基于绝对偏移）。
        assert!(p.map.source_of(0).is_some(), "后文应有 SourceMap");
        // 多个公式同段：每段文字各自成块。
        let doc = parse_document("前 $$a$$ 中 $$b$$ 后\n", false);
        let kinds: Vec<&str> = doc
            .blocks
            .iter()
            .map(|b| match b {
                MdBlock::Paragraph(_) => "para",
                MdBlock::MathBlock { .. } => "math",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, vec!["para", "math", "para", "math", "para"]);
    }
}
