//! 顶层块排版调度：内容列几何、逐块排版与缓存查询。

pub use crate::blocks_extra::TypesetLabels;
use crate::blocks_extra::{
    append_child, layout_blockquote, layout_frontmatter, layout_list, layout_mermaid_card,
    layout_toc,
};
use crate::code::layout_code_block;
use crate::inline::{layout_inline, layout_inline_with_bold, translate_item};
use crate::items::{
    CaretAnchor, DisplayItem, FontRole, HitKind, HitRegion, LaidBlock, LaidDocument, LayoutRect,
    OutlineEntry, TextMeasurer,
};
use crate::layout_cache::{BlockFlags, LayoutCache, SHED_BLOCKS, cache_key};
use crate::math::typeset_math;
use crate::mermaid::layout_mermaid;
use crate::table::layout_table;
use markdown::ast::{MarkdownDoc, MdBlock};
use mt_core::config::TextWidth;
use mt_core::theme::ResolvedTheme;
use std::collections::HashSet;
use std::ops::Range;

/// 处于光标焦点中的局部覆写块（用于实现源码揭示与 IME 预编辑）。
#[derive(Debug, Clone)]
pub struct LiveBlockOverride {
    pub block_index: usize,
    pub block: MdBlock,
}

pub struct TypesetOptions<'a> {
    pub viewport_width: f32,
    pub base_size: f32,
    pub text_width: TextWidth,
    pub theme: &'a ResolvedTheme,
    pub theme_hash: u64,
    pub live_override: Option<LiveBlockOverride>,
    pub folded_headings: &'a HashSet<usize>,
    pub labels: TypesetLabels<'a>,
    /// 行号栏宽度（像素），`0.0` 表示不设行号栏。只影响内容列的水平留白。
    pub gutter_width: f32,
    /// 段内软换行是否各占一行（编辑视图；行尾画软换行记号）。`false` 时按
    /// CommonMark 折成空格（预览与导出）。
    pub line_soft_breaks: bool,
    /// 本帧视口的纵向范围（文档坐标，像素）。长文档里离它较远的块只带高度、
    /// 不带图元，省掉每帧对全部图元的深拷贝；需要整篇图元的调用方（导出、
    /// 一次性排版）传 `0.0..f32::MAX`。
    pub visible_y: Range<f32>,
}

/// 块离视口超过这个距离（像素）就不带图元：留足余量，快速滚动时不会先露出空白。
const FAR_FROM_VIEWPORT: f32 = 1_500.0;

pub fn layout_document(
    doc: &MarkdownDoc,
    opts: &TypesetOptions<'_>,
    cache: &mut LayoutCache,
    measurer: &mut dyn TextMeasurer,
) -> LaidDocument {
    let max_col = match opts.text_width {
        TextWidth::Standard => 780.0,
        TextWidth::Wide => 1080.0,
        TextWidth::Full => (opts.viewport_width - 64.0).max(240.0),
    };
    // 水平留白：左右各 32。设行号栏时左侧再加栏宽，内容在余下的可用区里居中。
    let (content_width, content_left) = if opts.gutter_width > 0.0 {
        let pad_l = 32.0 + opts.gutter_width;
        let avail = (opts.viewport_width - pad_l - 32.0).max(0.0);
        let cap = match opts.text_width {
            TextWidth::Standard => 780.0,
            TextWidth::Wide => 1080.0,
            TextWidth::Full => avail.max(240.0),
        };
        let w = avail.clamp(240.0, cap);
        (w, pad_l + ((avail - w) * 0.5).max(0.0))
    } else {
        let w = (opts.viewport_width - 64.0).clamp(240.0, max_col);
        (w, ((opts.viewport_width - w) * 0.5).max(32.0))
    };
    let width_key = content_width.round() as u32;

    let pre_outline: Vec<(u8, String, usize)> = doc
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(idx, b)| match b {
            MdBlock::Heading { level, content, .. } => {
                Some((*level, content.text.trim().to_string(), idx))
            }
            _ => None,
        })
        .collect();

    let mut laid_blocks = Vec::with_capacity(doc.blocks.len());
    let mut tops = Vec::with_capacity(doc.blocks.len());
    let mut outline = Vec::with_capacity(pre_outline.len());
    let mut cur_y = 28.0f32;
    let mut fold_level: Option<u8> = None;
    // 块数超过 SHED_BLOCKS 的长文档只给视口附近的块带图元；短文档整篇保留。
    let shed_far = doc.blocks.len() > SHED_BLOCKS;
    let near_viewport = |top: f32, height: f32| {
        !shed_far
            || (top + height >= opts.visible_y.start - FAR_FROM_VIEWPORT
                && top <= opts.visible_y.end + FAR_FROM_VIEWPORT)
    };

    for (bi, raw_block) in doc.blocks.iter().enumerate() {
        let range = doc.ranges.get(bi).cloned().unwrap_or(0..0);
        let start_line = doc.start_lines.get(bi).copied().unwrap_or(0);
        let b_hash = doc.hashes.get(bi).copied().unwrap_or(bi as u64);

        if let MdBlock::Heading { level, content, .. } = raw_block {
            if let Some(fl) = fold_level
                && *level <= fl
            {
                fold_level = None;
            }
            if fold_level.is_none() {
                outline.push(OutlineEntry {
                    level: *level,
                    text: content.text.trim().to_string(),
                    block_index: bi,
                    y_top: cur_y,
                    source_byte: range.start,
                });
            }
        }

        if fold_level.is_some() {
            continue;
        }
        if let MdBlock::Heading { level, .. } = raw_block
            && opts.folded_headings.contains(&bi)
        {
            fold_level = Some(*level);
        }

        let live_match = opts.live_override.as_ref().filter(|ov| ov.block_index == bi);
        let is_live = live_match.is_some();
        let active_block = live_match.map(|ov| &ov.block).unwrap_or(raw_block);
        let is_folded = opts.folded_headings.contains(&bi);

        // 光标揭示块与目录占位符随光标 / 大纲变化，不进缓存。
        let cacheable = !is_live && !matches!(active_block, MdBlock::TocPlaceholder(_));
        let key = cache_key(
            b_hash,
            BlockFlags { folded: is_folded, line_soft_breaks: opts.line_soft_breaks },
            width_key,
            opts.theme_hash,
        );
        let cached_height = if cacheable { cache.height_of(key) } else { None };
        let was_cached = cached_height.is_some();
        let fresh = || {
            layout_top_block(
                bi,
                active_block,
                &range,
                start_line,
                b_hash,
                is_live,
                is_folded,
                content_width,
                opts.base_size,
                opts.line_soft_breaks,
                opts.theme,
                &opts.labels,
                &pre_outline,
                measurer,
            )
        };
        let mut laid = match cached_height {
            // 视口附近的块带图元；远端块只取不带图元的轻量副本。
            Some(height) if near_viewport(cur_y, height) => cache.get(key),
            Some(_) => cache.get_shed(key),
            None => None,
        }
        .unwrap_or_else(fresh);
        laid.relocate(bi, &range, start_line);
        if cacheable && !was_cached {
            cache.insert(key, laid.clone());
        }
        // 新排出来的块（或缓存里高度变了）落在视口外时同样不带图元。
        if !near_viewport(cur_y, laid.height) {
            laid.shed_items();
        }

        tops.push(cur_y);
        cur_y += laid.height;
        laid_blocks.push(laid);
    }

    LaidDocument {
        blocks: laid_blocks,
        tops,
        total_height: cur_y + 120.0,
        content_left,
        content_width,
        outline,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_top_block(
    bi: usize,
    block: &MdBlock,
    range: &Range<usize>,
    start_line: usize,
    block_hash: u64,
    is_live: bool,
    is_folded: bool,
    width: f32,
    base_size: f32,
    line_soft_breaks: bool,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    outline: &[(u8, String, usize)],
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let mut laid = layout_block_inner(
        bi,
        block,
        range,
        is_live,
        is_folded,
        width,
        base_size,
        line_soft_breaks,
        theme,
        labels,
        outline,
        measurer,
    );
    laid.source_range = range.clone();
    laid.start_line = start_line;
    laid.block_hash = block_hash;
    laid
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_block_inner(
    bi: usize,
    block: &MdBlock,
    _range: &Range<usize>,
    is_live: bool,
    is_folded: bool,
    width: f32,
    base_size: f32,
    line_soft_breaks: bool,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    outline: &[(u8, String, usize)],
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    match block {
        MdBlock::Paragraph(ic) => {
            let (h, items, hits, anchors) =
                layout_inline(ic, 0.0, 0.0, width, base_size, theme.text, line_soft_breaks, theme, measurer);
            LaidBlock {
                height: h + base_size * 0.68,
                items,
                hits,
                anchors,
                ..Default::default()
            }
        }
        MdBlock::Heading { level, content, .. } => {
            let ix = (*level as usize).saturating_sub(1).min(5);
            let sz = (base_size * theme.heading_scales[ix]).max(base_size * 0.9);
            let col = theme.heading_colors[ix];
            let top_pad = if *level <= 2 { base_size * 0.65 } else { base_size * 0.42 };
            let (h, mut items, mut hits, anchors) =
                layout_inline_with_bold(content, 0.0, top_pad, width, sz, col, true, line_soft_breaks, theme, measurer);
            let fold_sz = (sz * 0.46).clamp(9.0, 12.0);
            let first_lh = measurer.line_height(FontRole::ProseBold, sz);
            let fold_y = top_pad + ((first_lh - fold_sz) * 0.5).max(2.0);
            hits.push(HitRegion {
                rect: LayoutRect::new(-24.0, top_pad, 20.0, first_lh),
                kind: HitKind::HeadingFold(bi),
            });
            items.push(DisplayItem::TextRun {
                x: -20.0,
                y: fold_y,
                height: fold_sz + 4.0,
                text: if is_folded { "▶" } else { "▼" }.into(),
                role: FontRole::Prose,
                size: fold_sz,
                color: theme.text_secondary.with_alpha(0.55),
                underline: false,
                strike: false,
            });
            let mut total_h = top_pad + h + base_size * 0.5;
            if *level <= 2 {
                items.push(DisplayItem::Line {
                    x1: 0.0,
                    y1: top_pad + h + 5.0,
                    x2: width,
                    y2: top_pad + h + 5.0,
                    width: 1.0,
                    color: theme.border.with_alpha(0.75),
                });
                total_h += 8.0;
            }
            LaidBlock { height: total_h, items, hits, anchors, ..Default::default() }
        }
        MdBlock::Frontmatter { raw, range: fr, .. } => {
            layout_frontmatter(raw, fr, width, base_size, theme, labels, measurer)
        }
        MdBlock::CodeBlock { lang, code, fence_range, body_range, is_mermaid } => {
            if *is_mermaid && !is_live {
                return layout_mermaid_card(code, body_range, width, base_size, theme, labels, measurer);
            }
            let mut laid = layout_code_block(
                lang.as_deref(), code, fence_range, body_range, width, base_size, labels.copy_label, theme, measurer,
            );
            if *is_mermaid && is_live {
                let diag = layout_mermaid(code, width - 24.0, base_size, theme, measurer);
                let y0 = laid.height;
                let x_off = ((width - diag.width) * 0.5).max(8.0);
                laid.items.push(DisplayItem::FillRect {
                    rect: LayoutRect::new(0.0, y0, width, diag.height + 16.0),
                    radius: 8.0,
                    color: theme.bg_secondary.with_alpha(0.4),
                });
                laid.items.push(DisplayItem::StrokeRect {
                    rect: LayoutRect::new(0.0, y0, width, diag.height + 16.0),
                    radius: 8.0,
                    width: 1.0,
                    color: theme.border,
                });
                for mut it in diag.items {
                    translate_item(&mut it, x_off, y0 + 8.0);
                    laid.items.push(it);
                }
                laid.height += diag.height + 28.0;
            }
            laid
        }
        MdBlock::MathBlock { tex, range: mr } => {
            let mb = typeset_math(tex, base_size * 1.15, true, theme.text, measurer);
            let pad_y = 14.0f32;
            let math_h = (mb.asc + mb.desc + pad_y * 2.0).max(46.0);
            let rect = LayoutRect::new(0.0, 4.0, width, math_h);
            let mut items = vec![
                DisplayItem::FillRect {
                    rect,
                    radius: 8.0,
                    color: theme.bg_secondary.with_alpha(0.5),
                },
                DisplayItem::StrokeRect {
                    rect,
                    radius: 8.0,
                    width: 1.0,
                    color: theme.border.with_alpha(0.6),
                },
            ];
            let x_off = ((width - mb.width) * 0.5).max(16.0);
            let base_y = 4.0 + pad_y + mb.asc;
            for mut it in mb.items {
                translate_item(&mut it, x_off, base_y);
                items.push(it);
            }
            let mut total_h = math_h + 14.0;
            // live 源码逐行绘制 + 每行锚点。
            let mut anchors = Vec::new();
            if is_live {
                let lh = measurer.line_height(FontRole::Mono, base_size * 0.9);
                let mut src_y = math_h + 8.0;
                let mut byte = mr.start.saturating_add(2);
                for (li, line) in tex.lines().enumerate() {
                    let text = if li == 0 { format!("$${line}") } else { line.to_string() };
                    items.push(DisplayItem::TextRun {
                        x: 12.0,
                        y: src_y,
                        height: lh,
                        text,
                        role: FontRole::Mono,
                        size: base_size * 0.9,
                        color: theme.text_secondary,
                        underline: false,
                        strike: false,
                    });
                    anchors.push(CaretAnchor {
                        source_byte: byte.min(mr.end),
                        x: 12.0,
                        y: src_y,
                        h: lh,
                    });
                    byte += line.len() + 1;
                    src_y += lh;
                    total_h += lh;
                }
                // 闭 `$$` 行。
                items.push(DisplayItem::TextRun {
                    x: 12.0,
                    y: src_y,
                    height: lh,
                    text: "$$".into(),
                    role: FontRole::Mono,
                    size: base_size * 0.9,
                    color: theme.text_secondary,
                    underline: false,
                    strike: false,
                });
                anchors.push(CaretAnchor { source_byte: mr.end.saturating_sub(2), x: 12.0, y: src_y, h: lh });
                total_h += lh + 10.0;
            } else {
                anchors.push(CaretAnchor { source_byte: mr.start, x: x_off, y: 10.0, h: 24.0 });
            }
            LaidBlock { height: total_h, items, anchors, ..Default::default() }
        }
        MdBlock::BlockQuote { kind, blocks } => {
            layout_blockquote(*kind, blocks, bi, width, base_size, line_soft_breaks, theme, labels, outline, measurer)
        }
        MdBlock::List { ordered_start, items: list_items } => {
            layout_list(*ordered_start, list_items, bi, width, base_size, line_soft_breaks, theme, labels, outline, measurer)
        }
        MdBlock::Table { alignments, headers, rows, range: tr } => {
            layout_table(bi, alignments, headers, rows, tr, width, base_size, theme, measurer)
        }
        MdBlock::FootnoteDef { label, number, blocks, range: fr } => {
            // label 与序号一致时只显示 `[N]`，避免「[1] 1:」。
            let marker = if *label == number.to_string() {
                format!("[{number}]")
            } else {
                format!("[{number}] {label}:")
            };
            let mut items = vec![DisplayItem::TextRun {
                x: 0.0,
                y: 2.0,
                height: 20.0,
                text: marker,
                role: FontRole::ProseBold,
                size: base_size * 0.9,
                color: theme.link_color,
                underline: false,
                strike: false,
            }];
            let mut hits = Vec::new();
            let mut anchors = vec![CaretAnchor { source_byte: fr.start, x: 0.0, y: 2.0, h: 20.0 }];
            let mut y = 24.0f32;
            for sub in blocks {
                let child = layout_block_inner(
                    bi, sub, _range, is_live, false, width - 20.0, base_size * 0.94, line_soft_breaks, theme, labels, outline, measurer,
                );
                append_child(&mut items, &mut hits, &mut anchors, child, 20.0, &mut y);
            }
            LaidBlock { height: y + 8.0, items, hits, anchors, ..Default::default() }
        }
        MdBlock::ThematicBreak(r) => {
            let items = vec![DisplayItem::Line {
                x1: 0.0,
                y1: 14.0,
                x2: width,
                y2: 14.0,
                width: 2.0,
                color: theme.hr_color,
            }];
            let anchors = vec![CaretAnchor { source_byte: r.start, x: 0.0, y: 4.0, h: 18.0 }];
            LaidBlock { height: 28.0, items, anchors, ..Default::default() }
        }
        MdBlock::TocPlaceholder(r) => layout_toc(r, width, base_size, theme, labels, outline, measurer),
        MdBlock::HtmlBlock { raw, range: hr } => {
            let lh = measurer.line_height(FontRole::Mono, base_size * 0.85);
            let lines: Vec<&str> = raw.lines().take(6).collect();
            let h = (lines.len().max(1) as f32) * lh + 16.0;
            let rect = LayoutRect::new(0.0, 2.0, width, h);
            let mut items = vec![
                DisplayItem::FillRect {
                    rect,
                    radius: 6.0,
                    color: theme.bg_secondary.with_alpha(0.5),
                },
                DisplayItem::StrokeRect {
                    rect,
                    radius: 6.0,
                    width: 1.0,
                    color: theme.border,
                },
            ];
            for (li, l) in lines.into_iter().enumerate() {
                items.push(DisplayItem::TextRun {
                    x: 10.0,
                    y: 8.0 + li as f32 * lh,
                    height: lh,
                    text: l.to_string(),
                    role: FontRole::Mono,
                    size: base_size * 0.85,
                    color: theme.text_secondary,
                    underline: false,
                    strike: false,
                });
            }
            let anchors = vec![CaretAnchor { source_byte: hr.start, x: 10.0, y: 8.0, h: lh }];
            LaidBlock { height: h + 12.0, items, anchors, ..Default::default() }
        }
    }
}
