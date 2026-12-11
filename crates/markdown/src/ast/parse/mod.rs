//! 将 Markdown 文本单遍解析为 `MarkdownDoc`（含 Frontmatter、Math、Callouts、表格、Wiki 链接与图片属性）。

use super::inline::{
    InlineBuilder, hash_slice, level_u8, map_align, map_callout, md_options, parse_image_attrs,
};
use super::*;
mod containers;
use super::caret::{self, CaretContext};
use containers::{Container, active_inline, ensure_inline};
use crate::frontmatter::find_frontmatter;
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use std::collections::HashMap;
use std::ops::Range;

/// 单遍解析完整 Markdown 文档。
pub fn parse_document(src: &str, soft_breaks: bool) -> MarkdownDoc {
    parse_document_impl(src, soft_breaks, None, None)
}

pub(crate) fn parse_document_impl(
    src: &str,
    soft_breaks: bool,
    caret: Option<usize>,
    ime_preedit: Option<&str>,
) -> MarkdownDoc {
    let mut doc = MarkdownDoc {
        len_bytes: src.len(),
        ..Default::default()
    };
    let mut offset = 0usize;

    if let Some(bounds) = find_frontmatter(src) {
        if bounds.start == 0 {
            let fm_end = bounds.end.min(src.len());
            let raw = src[..fm_end].to_string();
            let lines_cnt = raw.lines().count();
            doc.blocks.push(MdBlock::Frontmatter {
                raw: raw.clone(),
                summary: format!("Frontmatter ({lines_cnt} lines)"),
                range: 0..fm_end,
            });
            doc.ranges.push(0..fm_end);
            doc.hashes.push(hash_slice(&raw));
            doc.start_lines.push(0);
            doc.leaves.push(LeafRange {
                range: 0..fm_end,
                block_index: 0,
                kind: LeafKind::Frontmatter,
            });
            offset = fm_end;
            while offset < src.len() && matches!(src.as_bytes()[offset], b'\r' | b'\n') {
                offset += 1;
            }
        }
    }

    let body = &src[offset..];
    let mut line_starts = vec![0usize];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let byte_to_line = |b: usize| line_starts.partition_point(|&s| s <= b).saturating_sub(1);

    let mut stack: Vec<Container> = Vec::new();
    let mut caret_ctx = caret.map(|c| CaretContext::new(c, ime_preedit));
    let mut fn_numbers: HashMap<String, usize> = HashMap::new();
    let mut next_fn = 1usize;

    let push_top = |block: MdBlock, range: Range<usize>, leaf_kind: Option<LeafKind>, doc: &mut MarkdownDoc| {
        let idx = doc.blocks.len();
        let slice = src.get(range.clone()).unwrap_or("");
        doc.blocks.push(block);
        doc.ranges.push(range.clone());
        doc.hashes.push(hash_slice(slice));
        doc.start_lines.push(byte_to_line(range.start));
        if let Some(kind) = leaf_kind {
            doc.leaves.push(LeafRange {
                range,
                block_index: idx,
                kind,
            });
        }
    };

    let attach_block = |stack: &mut Vec<Container>, block: MdBlock, range: Range<usize>, leaf_kind: Option<LeafKind>, doc: &mut MarkdownDoc| {
        if let Some(
            Container::BlockQuote(_, blocks, _)
            | Container::ListItem(_, _, blocks)
            | Container::FootnoteDef(_, blocks, _),
        ) = stack.last_mut()
        {
            if let Some(kind) = leaf_kind {
                let idx = doc.blocks.len();
                doc.leaves.push(LeafRange { range, block_index: idx, kind });
            }
            blocks.push(block);
            return;
        }
        push_top(block, range, leaf_kind, doc);
    };

    let flush_implicit_para = |stack: &mut Vec<Container>, doc: &mut MarkdownDoc| {
        if matches!(stack.last(), Some(Container::Paragraph(_, _, true))) {
            if let Some(Container::Paragraph(b, r, _)) = stack.pop() {
                let content = b.finish();
                let trimmed = content.text.trim();
                if trimmed == "[TOC]" || trimmed == "[[TOC]]" || trimmed == "::: toc :::" {
                    doc.has_toc = true;
                    attach_block(stack, MdBlock::TocPlaceholder(r.clone()), r, Some(LeafKind::Prose), doc);
                } else {
                    attach_block(stack, MdBlock::Paragraph(content), r, Some(LeafKind::Prose), doc);
                }
            }
        }
    };

    // 段落被行间公式打断时的切分：无论显式/隐式段落都挂出已积累内容
    //（空则丢弃），随后的文字由 `ensure_inline` 重开段落容器。
    let flush_any_para = |stack: &mut Vec<Container>, doc: &mut MarkdownDoc| {
        if matches!(stack.last(), Some(Container::Paragraph(..))) {
            if let Some(Container::Paragraph(b, r, _)) = stack.pop() {
                let content = b.finish();
                if content.text.trim().is_empty() {
                    return;
                }
                let trimmed = content.text.trim();
                if trimmed == "[TOC]" || trimmed == "[[TOC]]" || trimmed == "::: toc :::" {
                    doc.has_toc = true;
                    attach_block(stack, MdBlock::TocPlaceholder(r.clone()), r, Some(LeafKind::Prose), doc);
                } else {
                    attach_block(stack, MdBlock::Paragraph(content), r, Some(LeafKind::Prose), doc);
                }
            }
        }
    };

    let parser = Parser::new_ext(body, md_options()).into_offset_iter();
    for (event, rel_range) in parser {
        let range = (rel_range.start + offset)..(rel_range.end + offset);
        if let Some(ctx) = caret_ctx.as_mut() {
            ctx.observe(&event, &range);
        }
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::Paragraph(InlineBuilder::new(range.start), range, false));
                }
                Tag::Heading { level, id, .. } => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::Heading(
                        level_u8(level),
                        id.map(|s| s.to_string()),
                        InlineBuilder::new(range.start),
                        range,
                    ));
                }
                Tag::CodeBlock(kind) => {
                    flush_implicit_para(&mut stack, &mut doc);
                    let lang = match kind {
                        CodeBlockKind::Fenced(l) if !l.is_empty() => Some(l.to_string()),
                        _ => None,
                    };
                    stack.push(Container::Code(lang, String::new(), range.clone(), 0..0));
                }
                Tag::BlockQuote(kind) => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::BlockQuote(kind.map(map_callout), Vec::new(), range));
                }
                Tag::List(start) => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::List(start, Vec::new(), range));
                }
                Tag::Item => stack.push(Container::ListItem(None, None, Vec::new())),
                Tag::Table(aligns) => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::Table(
                        aligns.into_iter().map(map_align).collect(),
                        Vec::new(),
                        Vec::new(),
                        range,
                    ));
                }
                Tag::TableHead => stack.push(Container::TableHead(Vec::new())),
                Tag::TableRow => stack.push(Container::TableRow(Vec::new())),
                Tag::TableCell => stack.push(Container::TableCell(InlineBuilder::new(range.start), range)),
                Tag::FootnoteDefinition(label) => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::FootnoteDef(label.to_string(), Vec::new(), range));
                }
                Tag::HtmlBlock => {
                    flush_implicit_para(&mut stack, &mut doc);
                    stack.push(Container::Html(String::new(), range));
                }
                Tag::Strong => { if let Some(b) = ensure_inline(&mut stack, &range) { b.style.bold = true; } }
                Tag::Emphasis => { if let Some(b) = ensure_inline(&mut stack, &range) { b.style.italic = true; } }
                Tag::Strikethrough => { if let Some(b) = ensure_inline(&mut stack, &range) { b.style.strike = true; } }
                Tag::Superscript => { if let Some(b) = ensure_inline(&mut stack, &range) { b.style.superscript = true; } }
                Tag::Subscript => { if let Some(b) = ensure_inline(&mut stack, &range) { b.style.subscript = true; } }
                Tag::Link { dest_url, .. } => {
                    if let Some(b) = ensure_inline(&mut stack, &range) {
                        b.extra = InlineExtra::Link { url: dest_url.to_string() };
                    }
                }
                Tag::Image { dest_url, .. } => {
                    let _ = ensure_inline(&mut stack, &range);
                    stack.push(Container::Image(dest_url.to_string(), String::new(), range));
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Paragraph => {
                    if let Some(Container::Paragraph(mut b, r, _)) = stack.pop() {
                        if stack.is_empty() {
                            caret::maybe_reveal(caret_ctx.as_ref(), &mut b, src, &r, false);
                        }
                        let content = b.finish();
                        if content.text.trim().is_empty() {
                            continue;
                        }
                        let trimmed = content.text.trim();
                        if trimmed == "[TOC]" || trimmed == "[[TOC]]" || trimmed == "::: toc :::" {
                            doc.has_toc = true;
                            attach_block(&mut stack, MdBlock::TocPlaceholder(r.clone()), r, Some(LeafKind::Prose), &mut doc);
                        } else {
                            attach_block(&mut stack, MdBlock::Paragraph(content), r, Some(LeafKind::Prose), &mut doc);
                        }
                    }
                }
                TagEnd::Heading(_) => {
                    if let Some(Container::Heading(level, id, mut b, r)) = stack.pop() {
                        if stack.is_empty() {
                            caret::maybe_reveal(caret_ctx.as_ref(), &mut b, src, &r, true);
                        }
                        attach_block(
                            &mut stack,
                            MdBlock::Heading {
                                level,
                                id,
                                content: b.finish(),
                            },
                            r,
                            Some(LeafKind::Heading),
                            &mut doc,
                        );
                    }
                }
                TagEnd::CodeBlock => {
                    if let Some(Container::Code(lang, code, r, body)) = stack.pop() {
                        let is_mermaid = lang.as_deref() == Some("mermaid");
                        let block = MdBlock::CodeBlock {
                            lang,
                            code,
                            fence_range: r.clone(),
                            body_range: body,
                            is_mermaid,
                        };
                        attach_block(&mut stack, block, r, Some(LeafKind::Code), &mut doc);
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if let Some(Container::BlockQuote(kind, blocks, r)) = stack.pop() {
                        attach_block(&mut stack, MdBlock::BlockQuote { kind, blocks }, r, None, &mut doc);
                    }
                }
                TagEnd::List(_) => {
                    if let Some(Container::List(start, items, r)) = stack.pop() {
                        attach_block(&mut stack, MdBlock::List { ordered_start: start, items }, r, None, &mut doc);
                    }
                }
                TagEnd::Item => {
                    flush_implicit_para(&mut stack, &mut doc);
                    if let Some(Container::ListItem(checked, task_marker_byte, blocks)) = stack.pop() {
                        if let Some(Container::List(_, items, _)) = stack.last_mut() {
                            items.push(ListItemBlock {
                                checked,
                                task_marker_byte,
                                blocks,
                            });
                        }
                    }
                }
                TagEnd::TableCell => {
                    if let Some(Container::TableCell(b, r)) = stack.pop() {
                        let cell = TableCellContent {
                            content: b.finish(),
                            source_range: r,
                        };
                        if let Some(Container::TableHead(cells) | Container::TableRow(cells)) = stack.last_mut() {
                            cells.push(cell);
                        }
                    }
                }
                TagEnd::TableHead => {
                    if let Some(Container::TableHead(cells)) = stack.pop() {
                        if let Some(Container::Table(_, headers, _, _)) = stack.last_mut() {
                            *headers = cells;
                        }
                    }
                }
                TagEnd::TableRow => {
                    if let Some(Container::TableRow(cells)) = stack.pop() {
                        if let Some(Container::Table(_, _, rows, _)) = stack.last_mut() {
                            rows.push(cells);
                        }
                    }
                }
                TagEnd::Table => {
                    if let Some(Container::Table(pulldown_aligns, headers, rows, r)) = stack.pop() {
                        // AST 读取器消费 table seam 的结构：列数与对齐
                        // 由 seam 归一，事件流只负责给单元格挂行内格式。
                        let (alignments, num_cols) = crate::table::canonical_shape(
                            src.get(r.clone()).unwrap_or(""), pulldown_aligns,
                        );
                        let mut headers = headers;
                        headers.truncate(num_cols);
                        let rows: Vec<Vec<TableCellContent>> = rows
                            .into_iter()
                            .map(|mut row| { row.truncate(num_cols); row })
                            .collect();
                        attach_block(
                            &mut stack,
                            MdBlock::Table { alignments, headers, rows, range: r.clone() },
                            r,
                            Some(LeafKind::Table),
                            &mut doc,
                        );
                    }
                }
                TagEnd::FootnoteDefinition => {
                    if let Some(Container::FootnoteDef(label, blocks, r)) = stack.pop() {
                        let num = *fn_numbers.entry(label.clone()).or_insert_with(|| {
                            let n = next_fn;
                            next_fn += 1;
                            n
                        });
                        attach_block(
                            &mut stack,
                            MdBlock::FootnoteDef { label, number: num, blocks, range: r.clone() },
                            r,
                            None,
                            &mut doc,
                        );
                    }
                }
                TagEnd::HtmlBlock => {
                    if let Some(Container::Html(raw, r)) = stack.pop() {
                        attach_block(&mut stack, MdBlock::HtmlBlock { raw, range: r.clone() }, r, Some(LeafKind::Html), &mut doc);
                    }
                }
                TagEnd::Strong => { if let Some(b) = active_inline(&mut stack) { b.style.bold = false; } }
                TagEnd::Emphasis => { if let Some(b) = active_inline(&mut stack) { b.style.italic = false; } }
                TagEnd::Strikethrough => { if let Some(b) = active_inline(&mut stack) { b.style.strike = false; } }
                TagEnd::Superscript => { if let Some(b) = active_inline(&mut stack) { b.style.superscript = false; } }
                TagEnd::Subscript => { if let Some(b) = active_inline(&mut stack) { b.style.subscript = false; } }
                TagEnd::Link => { if let Some(b) = active_inline(&mut stack) { b.extra = InlineExtra::None; } }
                TagEnd::Image => {
                    if let Some(Container::Image(url, alt, img_range)) = stack.pop() {
                        let tail = src.get(img_range.end..).unwrap_or("");
                        let (width, align, _) = parse_image_attrs(tail);
                        if let Some(b) = active_inline(&mut stack) {
                            let placeholder = IMAGE_PLACEHOLDER.to_string();
                            b.push_generated(&placeholder, img_range.start, b.style, InlineExtra::None);
                            b.content.images.push(InlineImage {
                                url,
                                alt,
                                width,
                                align,
                                source_range: img_range,
                            });
                        }
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if let Some(Container::Code(_, buf, _, body_range)) = stack.last_mut() {
                    buf.push_str(&text);
                    // Text 事件的 range 就是代码体的真实字节区间（不含围栏行）。
                    if body_range.end == 0 {
                        *body_range = range.clone();
                    } else {
                        body_range.start = body_range.start.min(range.start);
                        body_range.end = body_range.end.max(range.end);
                    }
                } else if let Some(Container::Html(buf, _)) = stack.last_mut() {
                    buf.push_str(&text);
                } else if let Some(Container::Image(_, alt, _)) = stack.last_mut() {
                    alt.push_str(&text);
                } else if let Some(b) = ensure_inline(&mut stack, &range) {
                    b.push_mapped(&text, range.start);
                }
            }
            Event::Code(code) => {
                if let Some(b) = ensure_inline(&mut stack, &range) {
                    let prev = b.style;
                    b.style.code = true;
                    let src_start = src
                        .get(range.clone())
                        .and_then(|raw| raw.find(code.as_ref()))
                        .map_or(range.start, |i| range.start + i);
                    b.push_mapped(&code, src_start);
                    b.style = prev;
                }
            }
            Event::InlineMath(tex) => {
                if let Some(b) = ensure_inline(&mut stack, &range) {
                    let prev = b.style;
                    b.style.math = true;
                    b.push_generated(&tex, range.start, b.style, InlineExtra::None);
                    b.style = prev;
                }
            }
            Event::DisplayMath(tex) => {
                // 行间公式与同段文字按源码顺序排布：先挂出公式前的行内内容
                //（空则丢弃），公式后的文字由 `ensure_inline` 重开段落容器。
                flush_any_para(&mut stack, &mut doc);
                attach_block(
                    &mut stack,
                    MdBlock::MathBlock { tex: tex.to_string(), range: range.clone() },
                    range,
                    Some(LeafKind::Math),
                    &mut doc,
                );
            }
            Event::SoftBreak => {
                if let Some(b) = ensure_inline(&mut stack, &range) {
                    if soft_breaks {
                        // 「软换行」模式：当真实换行渲染（所见即所得与源码一致）。
                        b.push_generated("\n", range.start, b.style, InlineExtra::None);
                    } else {
                        // 严格 CommonMark：软换行折成空格，但画一个可见的
                        // ↵ 符号，否则换行在 WYSIWYG 里不可见。
                        let mut st = b.style;
                        st.soft_break = true;
                        b.push_generated("↵", range.start, st, InlineExtra::None);
                        b.push_generated(" ", range.start, b.style, InlineExtra::None);
                    }
                }
            }
            Event::HardBreak => {
                if let Some(b) = ensure_inline(&mut stack, &range) {
                    b.push_generated("\n", range.start, b.style, InlineExtra::None);
                }
            }
            Event::Rule => {
                flush_implicit_para(&mut stack, &mut doc);
                attach_block(&mut stack, MdBlock::ThematicBreak(range.clone()), range, Some(LeafKind::Rule), &mut doc);
            }
            Event::TaskListMarker(checked) => {
                for c in stack.iter_mut().rev() {
                    match c {
                        Container::ListItem(ch, mb, _) => {
                            *ch = Some(checked);
                            *mb = Some(range.start);
                            break;
                        }
                        Container::List(..) => break,
                        _ => {}
                    }
                }
            }
            Event::FootnoteReference(label) => {
                let num = *fn_numbers.entry(label.to_string()).or_insert_with(|| {
                    let n = next_fn;
                    next_fn += 1;
                    n
                });
                if let Some(b) = ensure_inline(&mut stack, &range) {
                    let mut st = b.style;
                    st.superscript = true;
                    b.push_generated(
                        &format!("[{num}]"),
                        range.start,
                        st,
                        InlineExtra::FootnoteRef {
                            label: label.to_string(),
                            number: num,
                        },
                    );
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if let Some(Container::Html(buf, _)) = stack.last_mut() {
                    buf.push_str(&html);
                } else if let Some(b) = ensure_inline(&mut stack, &range) {
                    b.push_generated(&html, range.start, b.style, InlineExtra::None);
                }
            }
        }
    }
    doc
}
