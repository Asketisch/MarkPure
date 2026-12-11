//! 定界符缩放、数学重音修饰与矩阵环境盒子排版。

use super::layout::layout_node;
use super::parse::{AccentKind, MathNode, MatrixDelim};
use super::MathBox;
use crate::inline::translate_item;
use crate::items::{DisplayItem, FontRole, TextMeasurer};
use mt_core::theme::RgbaColor;

pub(crate) fn layout_delim(
    left: &str,
    right: &str,
    body: &MathNode,
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let bb = layout_node(body, size, display_mode, color, measurer);
    let mut items = Vec::new();
    let mut x = 0.0f32;
    let top = -bb.asc;
    let bot = bb.desc;

    if !left.is_empty() {
        let w = draw_delimiter(left, true, x, top, bot, size, color, measurer, &mut items);
        x += w + 1.5;
    }
    for mut it in bb.items {
        translate_item(&mut it, x, 0.0);
        items.push(it);
    }
    x += bb.width;
    if !right.is_empty() {
        x += 1.5;
        let w = draw_delimiter(right, false, x, top, bot, size, color, measurer, &mut items);
        x += w;
    }

    MathBox {
        width: x,
        asc: bb.asc,
        desc: bb.desc,
        items,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_delimiter(
    sym: &str,
    is_left: bool,
    x: f32,
    top: f32,
    bot: f32,
    size: f32,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
    items: &mut Vec<DisplayItem>,
) -> f32 {
    let h = bot - top;
    if h <= size * 1.45 {
        let w = measurer.measure_width(sym, FontRole::Math, size);
        let lh = measurer.line_height(FontRole::Math, size);
        items.push(DisplayItem::TextRun {
            x,
            y: -lh * 0.72,
            height: lh,
            text: sym.to_string(),
            role: FontRole::Math,
            size,
            color,
            underline: false,
            strike: false,
        });
        return w;
    }
    let w = (size * 0.36).max(5.5);
    let sw = (size * 0.065).max(1.1);
    let mid_y = (top + bot) * 0.5;
    match sym {
        "(" | ")" => {
            let curve_x = if is_left { x + w * 0.2 } else { x + w * 0.8 };
            let edge_x = if is_left { x + w * 0.85 } else { x + w * 0.15 };
            items.push(DisplayItem::Polyline {
                points: vec![
                    (edge_x, top + 1.0),
                    (curve_x, top + h * 0.25),
                    (curve_x, bot - h * 0.25),
                    (edge_x, bot - 1.0),
                ],
                width: sw,
                color,
                closed: false,
                fill: None,
            });
        }
        "[" | "]" => {
            let spine_x = if is_left { x + w * 0.25 } else { x + w * 0.75 };
            let tip_x = if is_left { x + w * 0.85 } else { x + w * 0.15 };
            items.push(DisplayItem::Polyline {
                points: vec![
                    (tip_x, top + 1.0),
                    (spine_x, top + 1.0),
                    (spine_x, bot - 1.0),
                    (tip_x, bot - 1.0),
                ],
                width: sw,
                color,
                closed: false,
                fill: None,
            });
        }
        "{" | "}" => {
            let mid_x = x + w * 0.5;
            let tip_x = if is_left { x + w * 0.1 } else { x + w * 0.9 };
            let end_x = if is_left { x + w * 0.88 } else { x + w * 0.12 };
            items.push(DisplayItem::Polyline {
                points: vec![
                    (end_x, top + 1.0),
                    (mid_x, top + 3.0),
                    (mid_x, mid_y - 3.0),
                    (tip_x, mid_y),
                    (mid_x, mid_y + 3.0),
                    (mid_x, bot - 3.0),
                    (end_x, bot - 1.0),
                ],
                width: sw,
                color,
                closed: false,
                fill: None,
            });
        }
        "‖" => {
            items.push(DisplayItem::Line { x1: x + 2.0, y1: top, x2: x + 2.0, y2: bot, width: sw, color });
            items.push(DisplayItem::Line { x1: x + 5.0, y1: top, x2: x + 5.0, y2: bot, width: sw, color });
            return 7.0;
        }
        _ => {
            items.push(DisplayItem::Line {
                x1: x + w * 0.5,
                y1: top,
                x2: x + w * 0.5,
                y2: bot,
                width: sw,
                color,
            });
        }
    }
    w
}

pub(crate) fn layout_accent(
    kind: AccentKind,
    body: &MathNode,
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let mut bb = layout_node(body, size, display_mode, color, measurer);
    // 重音要贴在字母字形顶部：粗粒度地用字号近似字形顶（行盒 asc ≈ 1.17em，
    // 但小写字母字形顶只到约 0.5–0.7em——用行盒 asc 会把重音抬到半个字高
    // 以上的空中）。单一文本主体用「字形顶」；复杂主体（分式/根号等）
    // 仍旧用盒子顶。
    let glyph_top = match body {
        MathNode::Text { .. } => -(size * 0.72),
        _ => -bb.asc - 2.0,
    };
    let top = glyph_top.min(-bb.asc * 0.85);
    let sw = (size * 0.065).max(1.0);
    let w = bb.width.max(size * 0.4);
    match kind {
        AccentKind::Bar | AccentKind::Overline => {
            bb.items.push(DisplayItem::Line { x1: 0.5, y1: top, x2: w - 0.5, y2: top, width: sw, color });
            bb.asc += 4.0;
        }
        AccentKind::Underline => {
            let bot = bb.desc * 0.65;
            bb.items.push(DisplayItem::Line { x1: 0.5, y1: bot, x2: w - 0.5, y2: bot, width: sw, color });
            bb.desc = (bot + 2.0).max(bb.desc);
        }
        AccentKind::Hat => {
            bb.items.push(DisplayItem::Polyline {
                points: vec![(1.0, top + 2.5), (w * 0.5, top - 1.5), (w - 1.0, top + 2.5)],
                width: sw,
                color,
                closed: false,
                fill: None,
            });
            bb.asc += 5.0;
        }
        AccentKind::Tilde => {
            bb.items.push(DisplayItem::Polyline {
                points: vec![
                    (1.0, top + 1.5),
                    (w * 0.35, top - 1.0),
                    (w * 0.65, top + 1.5),
                    (w - 1.0, top - 1.0),
                ],
                width: sw,
                color,
                closed: false,
                fill: None,
            });
            bb.asc += 4.5;
        }
        AccentKind::Vec => {
            bb.items.push(DisplayItem::Line { x1: 1.0, y1: top, x2: w - 1.0, y2: top, width: sw, color });
            bb.items.push(DisplayItem::Polyline {
                points: vec![(w - 4.0, top - 2.5), (w - 0.5, top), (w - 4.0, top + 2.5)],
                width: sw,
                color,
                closed: false,
                fill: None,
            });
            bb.asc += 5.0;
        }
        AccentKind::Dot => {
            bb.items.push(DisplayItem::Line { x1: w * 0.5 - 1.0, y1: top, x2: w * 0.5 + 1.0, y2: top, width: sw * 1.6, color });
            bb.asc += 4.0;
        }
        AccentKind::Ddot => {
            bb.items.push(DisplayItem::Line { x1: w * 0.35 - 1.0, y1: top, x2: w * 0.35 + 1.0, y2: top, width: sw * 1.5, color });
            bb.items.push(DisplayItem::Line { x1: w * 0.65 - 1.0, y1: top, x2: w * 0.65 + 1.0, y2: top, width: sw * 1.5, color });
            bb.asc += 4.0;
        }
    }
    bb
}

pub(crate) fn layout_matrix(
    delim: MatrixDelim,
    rows: &[Vec<MathNode>],
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let mut laid_rows = Vec::with_capacity(rows.len());
    let mut num_cols = 0usize;
    for r in rows {
        num_cols = num_cols.max(r.len());
        let mut laid = Vec::with_capacity(r.len());
        for c in r {
            laid.push(layout_node(c, size, display_mode, color, measurer));
        }
        laid_rows.push(laid);
    }
    if num_cols == 0 || laid_rows.is_empty() {
        return MathBox {
            width: size,
            asc: size * 0.72,
            desc: size * 0.25,
            items: Vec::new(),
        };
    }

    let mut col_w = vec![0.0f32; num_cols];
    let mut row_asc = vec![size * 0.72; laid_rows.len()];
    let mut row_desc = vec![size * 0.25; laid_rows.len()];
    for (ri, r) in laid_rows.iter().enumerate() {
        for (ci, c) in r.iter().enumerate() {
            col_w[ci] = col_w[ci].max(c.width);
            row_asc[ri] = row_asc[ri].max(c.asc);
            row_desc[ri] = row_desc[ri].max(c.desc);
        }
    }

    let col_gap = (size * 0.7).max(8.0);
    let row_gap = (size * 0.32).max(4.0);
    let total_h: f32 = row_asc
        .iter()
        .zip(&row_desc)
        .map(|(a, d)| a + d)
        .sum::<f32>()
        + row_gap * (laid_rows.len().saturating_sub(1) as f32);
    let inner_w: f32 = col_w.iter().sum::<f32>() + col_gap * (num_cols.saturating_sub(1) as f32);
    let top_y = -(total_h * 0.5) - size * 0.25;
    let bot_y = top_y + total_h;

    let mut items = Vec::new();
    let (l_sym, r_sym) = match delim {
        MatrixDelim::None => ("", ""),
        MatrixDelim::Paren => ("(", ")"),
        MatrixDelim::Bracket => ("[", "]"),
        MatrixDelim::Brace => ("{", "}"),
        MatrixDelim::Bar => ("|", "|"),
        MatrixDelim::Cases => ("{", ""),
    };
    let mut x_off = 0.0f32;
    if !l_sym.is_empty() {
        let dw = draw_delimiter(l_sym, true, 0.0, top_y, bot_y, size, color, measurer, &mut items);
        x_off += dw + 4.0;
    }

    let mut cur_y = top_y;
    for (ri, r) in laid_rows.into_iter().enumerate() {
        let base_y = cur_y + row_asc[ri];
        let mut cx = x_off;
        for (ci, c) in r.into_iter().enumerate() {
            let cell_x = if delim == MatrixDelim::Cases {
                cx
            } else {
                cx + (col_w[ci] - c.width) * 0.5
            };
            for mut it in c.items {
                translate_item(&mut it, cell_x, base_y);
                items.push(it);
            }
            cx += col_w[ci] + col_gap;
        }
        cur_y += row_asc[ri] + row_desc[ri] + row_gap;
    }

    let mut total_w = x_off + inner_w;
    if !r_sym.is_empty() {
        total_w += 4.0;
        let dw = draw_delimiter(r_sym, false, total_w, top_y, bot_y, size, color, measurer, &mut items);
        total_w += dw;
    }

    MathBox {
        width: total_w,
        asc: -top_y,
        desc: bot_y,
        items,
    }
}
