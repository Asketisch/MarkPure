//! GFM 表格列宽自适应计算、网格边框绘制与超宽横向滚动区间支持。

use crate::inline::layout_inline_with_bold;
use crate::items::*;
use markdown::ast::TableCellContent;
use markdown::table::CellAlign;
use mt_core::theme::ResolvedTheme;
use std::ops::Range;

/// 排版 Markdown 表格，支持自适应列宽与横向溢出滚动元信息。
#[allow(clippy::too_many_arguments)]
pub fn layout_table(
    block_index: usize,
    alignments: &[CellAlign],
    headers: &[TableCellContent],
    rows: &[Vec<TableCellContent>],
    range: &Range<usize>,
    available_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let cell_size = (base_size * 0.9).max(12.0);
    let cell_pad_x = 12.0;
    let cell_pad_y = 8.0;
    let num_cols = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);

    let mut col_widths = vec![72.0_f32; num_cols];
    for (c, cell) in headers.iter().enumerate() {
        let w = measurer.measure_width(&cell.content.text, FontRole::ProseBold, cell_size)
            + cell_pad_x * 2.0;
        col_widths[c] = col_widths[c].max(w.min(320.0));
    }
    for row in rows {
        for (c, cell) in row.iter().enumerate() {
            let w = measurer.measure_width(&cell.content.text, FontRole::Prose, cell_size)
                + cell_pad_x * 2.0;
            col_widths[c] = col_widths[c].max(w.min(320.0));
        }
    }

    let natural_w: f32 = col_widths.iter().sum();
    let table_w = natural_w.max(available_width.min(natural_w));
    let mut items = Vec::new();
    let mut hits = Vec::new();
    let mut anchors = Vec::new();

    let mut y = 0.0_f32;
    let total_rows = 1 + rows.len();

    let mut row_heights = Vec::with_capacity(total_rows);
    for r_idx in 0..total_rows {
        let is_header = r_idx == 0;
        let cells = if is_header {
            headers
        } else {
            &rows[r_idx - 1]
        };
        let mut max_h = measurer.line_height(FontRole::Prose, cell_size) + cell_pad_y * 2.0;
        for (c_idx, cell) in cells.iter().enumerate() {
            let cw = (col_widths[c_idx] - cell_pad_x * 2.0).max(24.0);
            let (h, _, _, _) = layout_inline_with_bold(
                &cell.content,
                0.0,
                0.0,
                cw,
                cell_size,
                theme.text,
                is_header,
                false,
                theme,
                measurer,
            );
            max_h = max_h.max(h + cell_pad_y * 2.0);
        }
        row_heights.push(max_h);
    }

    let total_h: f32 = row_heights.iter().sum();

    // 外框底色
    items.push(DisplayItem::FillRect {
        rect: LayoutRect::new(0.0, 0.0, table_w, total_h),
        radius: 6.0,
        color: theme.bg,
    });
    // 表头底色
    items.push(DisplayItem::FillRect {
        rect: LayoutRect::new(0.0, 0.0, table_w, row_heights[0]),
        radius: 6.0,
        color: theme.table_header_bg,
    });

    for r_idx in 0..total_rows {
        let is_header = r_idx == 0;
        let rh = row_heights[r_idx];
        // 斑马纹偶数字段行底色
        if !is_header && r_idx % 2 == 0 {
            items.push(DisplayItem::FillRect {
                rect: LayoutRect::new(0.0, y, table_w, rh),
                radius: 0.0,
                color: theme.bg_secondary.with_alpha(0.5),
            });
        }
        let cells = if is_header {
            headers
        } else {
            &rows[r_idx - 1]
        };
        let mut x = 0.0_f32;
        for (c_idx, &cw) in col_widths.iter().enumerate() {
            if let Some(cell) = cells.get(c_idx) {
                let inner_w = (cw - cell_pad_x * 2.0).max(20.0);
                let text_w = measurer
                    .measure_width(
                        &cell.content.text,
                        if is_header { FontRole::ProseBold } else { FontRole::Prose },
                        cell_size,
                    )
                    .min(inner_w);
                let align = alignments.get(c_idx).copied().unwrap_or_default();
                let dx = match align {
                    CellAlign::Center => ((inner_w - text_w) * 0.5).max(0.0),
                    CellAlign::Right => (inner_w - text_w).max(0.0),
                    _ => 0.0,
                };
                let (_, mut c_items, c_hits, c_anchors) = layout_inline_with_bold(
                    &cell.content,
                    x + cell_pad_x + dx,
                    y + cell_pad_y,
                    inner_w,
                    cell_size,
                    theme.text,
                    is_header,
                    false,
                    theme,
                    measurer,
                );
                items.append(&mut c_items);
                hits.extend(c_hits);
                anchors.extend(c_anchors);
            }
            hits.push(HitRegion {
                rect: LayoutRect::new(x, y, cw, rh),
                kind: HitKind::TableCell {
                    block_index,
                    row: r_idx,
                    col: c_idx,
                },
            });
            x += cw;
        }
        if r_idx + 1 < total_rows {
            items.push(DisplayItem::Line {
                x1: 0.0,
                y1: y + rh,
                x2: table_w,
                y2: y + rh,
                width: 1.0,
                color: theme.table_border,
            });
        }
        y += rh;
    }

    // 竖线与外框
    let mut vx = 0.0_f32;
    for cw in col_widths.iter().take(num_cols.saturating_sub(1)) {
        vx += cw;
        items.push(DisplayItem::Line {
            x1: vx,
            y1: 0.0,
            x2: vx,
            y2: total_h,
            width: 1.0,
            color: theme.table_border,
        });
    }
    items.push(DisplayItem::StrokeRect {
        rect: LayoutRect::new(0.0, 0.0, table_w, total_h),
        radius: 6.0,
        width: 1.0,
        color: theme.table_border,
    });

    let scroller = (table_w > available_width).then_some(TableScroll {
        rect: LayoutRect::new(0.0, 0.0, available_width, total_h),
        content_width: table_w,
    });

    LaidBlock {
        height: total_h + 12.0,
        items,
        hits,
        anchors,
        scroller,
        source_range: range.clone(),
        start_line: 0,
        block_hash: 0,
        block_index: 0,
        shed: false,
    }
}
