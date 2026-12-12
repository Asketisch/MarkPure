//! 引用块、Callout、有序/无序/任务列表、Frontmatter、Mermaid 卡片与目录占位符排版辅助实现。

use crate::blocks::layout_block_inner;
use crate::inline::translate_item;
use crate::items::{
    CaretAnchor, DisplayItem, FontRole, HitKind, HitRegion, LaidBlock, LayoutRect, TextMeasurer,
};
use crate::mermaid::layout_mermaid;
use markdown::ast::{CalloutKind, MdBlock};
use mt_core::theme::{ResolvedTheme, RgbaColor};
use std::ops::Range;

/// 排版引擎中可见 UI 文本的本地化标签集合。
#[derive(Debug, Clone, Copy)]
pub struct TypesetLabels<'a> {
    pub toc_title: &'a str,
    pub copy_label: &'a str,
    pub zoom_label: &'a str,
    pub frontmatter_label: &'a str,
    pub callout_note: &'a str,
    pub callout_tip: &'a str,
    pub callout_important: &'a str,
    pub callout_warning: &'a str,
    pub callout_caution: &'a str,
}

impl Default for TypesetLabels<'static> {
    fn default() -> Self {
        Self {
            toc_title: "Table of Contents",
            copy_label: "Copy",
            zoom_label: "Zoom",
            frontmatter_label: "FRONTMATTER",
            callout_note: "Note",
            callout_tip: "Tip",
            callout_important: "Important",
            callout_warning: "Warning",
            callout_caution: "Caution",
        }
    }
}

fn callout_style<'a>(kind: CalloutKind, labels: &TypesetLabels<'a>) -> (&'a str, RgbaColor) {
    match kind {
        CalloutKind::Note => (labels.callout_note, RgbaColor::rgb(0x09, 0x69, 0xda)),
        CalloutKind::Tip => (labels.callout_tip, RgbaColor::rgb(0x1a, 0x7f, 0x37)),
        CalloutKind::Important => (labels.callout_important, RgbaColor::rgb(0x82, 0x50, 0xdf)),
        CalloutKind::Warning => (labels.callout_warning, RgbaColor::rgb(0xbf, 0x87, 0x00)),
        CalloutKind::Caution => (labels.callout_caution, RgbaColor::rgb(0xcf, 0x22, 0x2e)),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_blockquote(
    kind: Option<CalloutKind>,
    blocks: &[MdBlock],
    bi: usize,
    width: f32,
    base_size: f32,
    line_soft_breaks: bool,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    outline: &[(u8, String, usize)],
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let mut items = Vec::new();
    let mut hits = Vec::new();
    let mut anchors = Vec::new();
    let mut y = 10.0f32;
    let bar_col = kind.map(|k| callout_style(k, labels).1).unwrap_or(theme.blockquote_border);
    let bg_col = if let Some(k) = kind {
        callout_style(k, labels).1.with_alpha(0.09)
    } else {
        theme.blockquote_bg
    };

    if let Some(k) = kind {
        let (title, col) = callout_style(k, labels);
        items.push(DisplayItem::TextRun {
            x: 16.0,
            y: 9.0,
            height: 20.0,
            text: format!("◆ {title}"),
            role: FontRole::ProseBold,
            size: base_size * 0.94,
            color: col,
            underline: false,
            strike: false,
        });
        y = 32.0;
    }

    let inner_w = (width - 28.0).max(120.0);
    for sub in blocks {
        let child = layout_block_inner(
            bi, sub, &(0..0), false, false, inner_w, base_size, line_soft_breaks, theme, labels, outline, measurer,
        );
        append_child(&mut items, &mut hits, &mut anchors, child, 16.0, &mut y);
    }

    let h = (y + 4.0).max(34.0);
    let mut final_items = vec![
        DisplayItem::FillRect {
            rect: LayoutRect::new(0.0, 2.0, width, h),
            radius: 6.0,
            color: bg_col,
        },
        DisplayItem::FillRect {
            rect: LayoutRect::new(0.0, 2.0, 4.0, h),
            radius: 2.0,
            color: bar_col,
        },
    ];
    final_items.extend(items);
    LaidBlock { height: h + 14.0, items: final_items, hits, anchors, ..Default::default() }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_list(
    ordered_start: Option<u64>,
    list_items: &[markdown::ast::ListItemBlock],
    bi: usize,
    width: f32,
    base_size: f32,
    line_soft_breaks: bool,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    outline: &[(u8, String, usize)],
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let mut items = Vec::new();
    let mut hits = Vec::new();
    let mut anchors = Vec::new();
    let mut y = 0.0f32;
    let indent = 26.0f32;
    let inner_w = (width - indent).max(120.0);
    let start_num = ordered_start.unwrap_or(1);
    let first_lh = measurer.line_height(FontRole::Prose, base_size);

    for (idx, li) in list_items.iter().enumerate() {
        let item_y = y;
        if let Some(checked) = li.checked {
            let cb_size = 15.0;
            let cb_y = item_y + ((first_lh - cb_size) * 0.5).max(2.0);
            let box_rect = LayoutRect::new(4.0, cb_y, cb_size, cb_size);
            if checked {
                items.push(DisplayItem::FillRect {
                    rect: box_rect,
                    radius: 4.0,
                    color: theme.accent,
                });
                let tick_col = theme.menu_hover_text;
                items.push(DisplayItem::Polyline {
                    points: vec![
                        (box_rect.x + 3.2, box_rect.y + 7.6),
                        (box_rect.x + 6.4, box_rect.y + 10.8),
                        (box_rect.x + 11.8, box_rect.y + 4.4),
                    ],
                    width: 1.8,
                    color: tick_col,
                    closed: false,
                    fill: None,
                });
            } else {
                items.push(DisplayItem::FillRect {
                    rect: box_rect,
                    radius: 4.0,
                    color: theme.bg_secondary,
                });
                items.push(DisplayItem::StrokeRect {
                    rect: box_rect,
                    radius: 4.0,
                    width: 1.4,
                    color: theme.text_secondary,
                });
            }
            if let Some(tb) = li.task_marker_byte {
                hits.push(HitRegion {
                    rect: LayoutRect::new(box_rect.x - 2.0, box_rect.y - 2.0, cb_size + 4.0, cb_size + 4.0),
                    kind: HitKind::Checkbox { source_byte: tb, checked },
                });
            }
        } else {
            let marker = if ordered_start.is_some() {
                format!("{}.", start_num + idx as u64)
            } else {
                "•".into()
            };
            items.push(DisplayItem::TextRun {
                x: 4.0,
                y: item_y,
                height: first_lh,
                text: marker,
                role: FontRole::ProseBold,
                size: base_size,
                color: theme.accent,
                underline: false,
                strike: false,
            });
        }

        if li.blocks.is_empty() {
            y += first_lh + 4.0;
        } else {
            for sub in &li.blocks {
                let child = layout_block_inner(
                    bi, sub, &(0..0), false, false, inner_w, base_size, line_soft_breaks, theme, labels, outline, measurer,
                );
                append_child(&mut items, &mut hits, &mut anchors, child, indent, &mut y);
            }
            // 紧缩列表项微调行距
            y = (y - base_size * 0.25).max(item_y + first_lh + 2.0);
        }
    }
    LaidBlock { height: y + 8.0, items, hits, anchors, ..Default::default() }
}

pub(crate) fn layout_frontmatter(
    raw: &str,
    range: &Range<usize>,
    width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let mono_sz = (base_size * 0.84).max(11.0);
    let lh = measurer.line_height(FontRole::Mono, mono_sz);
    let body_lines: Vec<&str> = raw
        .lines()
        .filter(|l| l.trim() != "---" && l.trim() != "+++")
        .take(6)
        .collect();
    let header_h = 24.0;
    let body_h = (body_lines.len().max(1) as f32) * lh + 14.0;
    let total_h = header_h + body_h;
    let rect = LayoutRect::new(0.0, 4.0, width, total_h);
    let mut items = vec![
        DisplayItem::FillRect { rect, radius: 6.0, color: theme.bg_secondary.with_alpha(0.75) },
        DisplayItem::StrokeRect { rect, radius: 6.0, width: 1.0, color: theme.border },
        DisplayItem::Line {
            x1: 0.0,
            y1: 4.0 + header_h,
            x2: width,
            y2: 4.0 + header_h,
            width: 1.0,
            color: theme.border,
        },
        DisplayItem::TextRun {
            x: 12.0,
            y: 8.0,
            height: 16.0,
            text: labels.frontmatter_label.to_string(),
            role: FontRole::ProseBold,
            size: 10.5,
            color: theme.text_secondary,
            underline: false,
            strike: false,
        },
    ];
    for (i, line) in body_lines.iter().enumerate() {
        items.push(DisplayItem::TextRun {
            x: 12.0,
            y: 4.0 + header_h + 7.0 + (i as f32) * lh,
            height: lh,
            text: (*line).to_string(),
            role: FontRole::Mono,
            size: mono_sz,
            color: theme.text_secondary,
            underline: false,
            strike: false,
        });
    }
    let anchors = vec![CaretAnchor { source_byte: range.start, x: 12.0, y: 8.0, h: lh }];
    LaidBlock { height: total_h + 14.0, items, anchors, ..Default::default() }
}

pub(crate) fn layout_mermaid_card(
    code: &str,
    body_range: &Range<usize>,
    width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let diag = layout_mermaid(code, width - 28.0, base_size, theme, measurer);
    let header_h = 28.0;
    let card = LayoutRect::new(0.0, 4.0, width, header_h + diag.height + 20.0);
    let mut items = vec![
        DisplayItem::FillRect { rect: card, radius: 8.0, color: theme.bg_secondary.with_alpha(0.45) },
        DisplayItem::FillRect {
            rect: LayoutRect::new(0.0, 4.0, width, header_h),
            radius: 8.0,
            color: theme.bg_secondary.with_alpha(0.8),
        },
        DisplayItem::Line {
            x1: 0.0,
            y1: 4.0 + header_h,
            x2: width,
            y2: 4.0 + header_h,
            width: 1.0,
            color: theme.border,
        },
        DisplayItem::StrokeRect { rect: card, radius: 8.0, width: 1.0, color: theme.border },
        DisplayItem::TextRun {
            x: 12.0,
            y: 10.0,
            height: 16.0,
            text: "mermaid".into(),
            role: FontRole::Mono,
            size: 11.0,
            color: theme.text_secondary,
            underline: false,
            strike: false,
        },
    ];

    let copy_w = (measurer.measure_width(labels.copy_label, FontRole::Prose, 11.0) + 14.0).max(44.0);
    let zoom_w = (measurer.measure_width(labels.zoom_label, FontRole::Prose, 11.0) + 14.0).max(44.0);
    let copy_rect = LayoutRect::new(width - copy_w - 8.0, 8.0, copy_w, 20.0);
    let zoom_rect = LayoutRect::new(copy_rect.x - zoom_w - 6.0, 8.0, zoom_w, 20.0);

    for (btn_rect, lbl) in [(zoom_rect, labels.zoom_label), (copy_rect, labels.copy_label)] {
        items.push(DisplayItem::FillRect { rect: btn_rect, radius: 4.0, color: theme.bg.with_alpha(0.6) });
        items.push(DisplayItem::StrokeRect { rect: btn_rect, radius: 4.0, width: 1.0, color: theme.border });
        items.push(DisplayItem::TextRun {
            x: btn_rect.x + 7.0,
            y: btn_rect.y + 2.0,
            height: 16.0,
            text: lbl.to_string(),
            role: FontRole::Prose,
            size: 11.0,
            color: theme.text_secondary,
            underline: false,
            strike: false,
        });
    }

    let x_off = ((width - diag.width) * 0.5).max(12.0);
    for mut it in diag.items {
        translate_item(&mut it, x_off, 4.0 + header_h + 10.0);
        items.push(it);
    }

    // 复制按钮热区在前，避免被整卡缩放热区遮蔽
    let hits = vec![
        HitRegion { rect: copy_rect, kind: HitKind::CodeCopy(code.to_string()) },
        HitRegion { rect: zoom_rect, kind: HitKind::DiagramZoom(code.to_string()) },
        HitRegion {
            rect: LayoutRect::new(0.0, 4.0 + header_h, width, diag.height + 20.0),
            kind: HitKind::DiagramZoom(code.to_string()),
        },
    ];
    // 逐源码行一个锚点：光标进入 Mermaid 块时能落在具体行（与数学块
    // live 源码同一策略）。字节自 body_range（代码体）起算。
    let mono_h = measurer.line_height(FontRole::Mono, base_size * 0.9);
    let mut byte = body_range.start;
    let mut anchors = Vec::new();
    for line in code.lines() {
        anchors.push(CaretAnchor {
            source_byte: byte.min(body_range.end),
            x: 12.0,
            y: 4.0 + header_h + 10.0 + anchors.len() as f32 * mono_h,
            h: mono_h,
        });
        byte += line.len() + 1;
    }
    if anchors.is_empty() {
        anchors.push(CaretAnchor { source_byte: body_range.start, x: 12.0, y: 4.0 + header_h + 10.0, h: 22.0 });
    }
    LaidBlock { height: card.h + 14.0, items, hits, anchors, ..Default::default() }
}

pub(crate) fn layout_toc(
    range: &Range<usize>,
    width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    labels: &TypesetLabels<'_>,
    outline: &[(u8, String, usize)],
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let fsz = base_size * 0.92;
    let lh = measurer.line_height(FontRole::Prose, fsz);
    let rows = outline.len().max(1);
    let h = 40.0 + (rows as f32) * lh;
    let rect = LayoutRect::new(0.0, 4.0, width, h);
    let mut items = vec![
        DisplayItem::FillRect { rect, radius: 8.0, color: theme.bg_secondary.with_alpha(0.65) },
        DisplayItem::StrokeRect { rect, radius: 8.0, width: 1.0, color: theme.border },
        DisplayItem::TextRun {
            x: 14.0,
            y: 12.0,
            height: 20.0,
            text: labels.toc_title.to_string(),
            role: FontRole::ProseBold,
            size: fsz,
            color: theme.text_secondary,
            underline: false,
            strike: false,
        },
    ];
    let mut hits = Vec::new();
    for (i, (lvl, title, bi)) in outline.iter().enumerate() {
        let indent = 16.0 + (lvl.saturating_sub(1) as f32) * 16.0;
        let ry = 36.0 + i as f32 * lh;
        let tw = measurer.measure_width(title, FontRole::Prose, fsz);
        items.push(DisplayItem::TextRun {
            x: indent,
            y: ry,
            height: lh,
            text: title.clone(),
            role: FontRole::Prose,
            size: fsz,
            color: theme.link_color,
            underline: false,
            strike: false,
        });
        hits.push(HitRegion {
            rect: LayoutRect::new(indent, ry, tw, lh),
            kind: HitKind::Link(format!("#block:{bi}")),
        });
    }
    let anchors = vec![CaretAnchor { source_byte: range.start, x: 14.0, y: 12.0, h: lh }];
    LaidBlock { height: h + 14.0, items, hits, anchors, ..Default::default() }
}

pub(crate) fn append_child(
    items: &mut Vec<DisplayItem>,
    hits: &mut Vec<HitRegion>,
    anchors: &mut Vec<CaretAnchor>,
    child: LaidBlock,
    dx: f32,
    cur_y: &mut f32,
) {
    let dy = *cur_y;
    for mut it in child.items {
        translate_item(&mut it, dx, dy);
        items.push(it);
    }
    for mut h in child.hits {
        h.rect = h.rect.translate(dx, dy);
        hits.push(h);
    }
    for mut a in child.anchors {
        a.x += dx;
        a.y += dy;
        anchors.push(a);
    }
    *cur_y += child.height;
}
