//! 纯 Rust TeX 盒子递归排版：输出相对于 `(0.0, baseline = 0.0)` 的 `MathBox`。

use super::MathBox;
use super::parse::MathNode;
use crate::inline::translate_item;
use crate::items::{DisplayItem, FontRole, TextMeasurer};
use mt_core::theme::RgbaColor;

impl MathBox {
    pub fn total_height(&self) -> f32 {
        self.asc + self.desc
    }
}

pub fn layout_node(
    node: &MathNode,
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    match node {
        MathNode::Space(em) => MathBox {
            width: (size * *em).max(0.0),
            asc: size * 0.72,
            desc: size * 0.25,
            items: Vec::new(),
        },
        MathNode::Text {
            text,
            upright,
            large_op,
        } => layout_text(text, *upright, *large_op, display_mode, size, color, measurer),
        MathNode::Row(children) => layout_row(children, size, display_mode, color, measurer),
        MathNode::Frac { num, den, bar } => {
            layout_frac(num, den, *bar, size, display_mode, color, measurer)
        }
        MathNode::Sqrt { index, body } => {
            layout_sqrt(index.as_deref(), body, size, display_mode, color, measurer)
        }
        MathNode::Script { base, sup, sub } => {
            layout_script(base, sup.as_deref(), sub.as_deref(), size, display_mode, color, measurer)
        }
        MathNode::Delim { left, right, body } => {
            super::constructs::layout_delim(left, right, body, size, display_mode, color, measurer)
        }
        MathNode::Accent { kind, body } => {
            super::constructs::layout_accent(*kind, body, size, display_mode, color, measurer)
        }
        MathNode::Matrix { delim, rows } => {
            super::constructs::layout_matrix(*delim, rows, size, display_mode, color, measurer)
        }
    }
}

fn layout_text(
    text: &str,
    upright: bool,
    large_op: bool,
    display_mode: bool,
    size: f32,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    if text.is_empty() {
        return MathBox {
            width: 0.0,
            asc: size * 0.72,
            desc: size * 0.25,
            items: Vec::new(),
        };
    }
    let scale = if large_op && display_mode { 1.32 } else if large_op { 1.12 } else { 1.0 };
    let draw_sz = size * scale;
    let role = if upright { FontRole::Math } else { FontRole::ProseItalic };
    let w = measurer.measure_width(text, role, draw_sz);
    let lh = measurer.line_height(role, draw_sz);
    let pad = if is_binary_rel(text) { size * 0.16 } else { 0.0 };
    let asc = lh * 0.72;
    let desc = lh * 0.28;
    let items = vec![DisplayItem::TextRun {
        x: pad,
        y: -asc,
        height: lh,
        text: text.to_string(),
        role,
        size: draw_sz,
        color,
        underline: false,
        strike: false,
    }];
    MathBox {
        width: w + pad * 2.0,
        asc,
        desc,
        items,
    }
}

fn is_binary_rel(t: &str) -> bool {
    matches!(
        t,
        "+" | "-" | "=" | "<" | ">" | "≤" | "≥" | "≠" | "≈" | "≡" | "×" | "÷" | "±" | "∓"
            | "→" | "←" | "↔" | "⇒" | "⇐" | "⇔" | "∈" | "∉" | "∪" | "∩"
    )
}

fn layout_row(
    children: &[MathNode],
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let mut x = 0.0f32;
    let mut asc = size * 0.72;
    let mut desc = size * 0.25;
    let mut items = Vec::new();
    for ch in children {
        let b = layout_node(ch, size, display_mode, color, measurer);
        for mut item in b.items {
            translate_item(&mut item, x, 0.0);
            items.push(item);
        }
        x += b.width;
        asc = asc.max(b.asc);
        desc = desc.max(b.desc);
    }
    MathBox {
        width: x,
        asc,
        desc,
        items,
    }
}

fn layout_frac(
    num: &MathNode,
    den: &MathNode,
    bar: bool,
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let sub_sz = if display_mode { size * 0.88 } else { size * 0.72 };
    let nb = layout_node(num, sub_sz, false, color, measurer);
    let db = layout_node(den, sub_sz, false, color, measurer);
    let inner_w = nb.width.max(db.width);
    let pad_x = (size * 0.15).max(2.0);
    let width = inner_w + pad_x * 2.0;
    let axis_y = -size * 0.28;
    let gap = (size * 0.14).max(2.0);

    let num_base = axis_y - gap - nb.desc;
    let den_base = axis_y + gap + db.asc;
    let num_x = (width - nb.width) * 0.5;
    let den_x = (width - db.width) * 0.5;

    let mut items = Vec::with_capacity(nb.items.len() + db.items.len() + 1);
    for mut it in nb.items {
        translate_item(&mut it, num_x, num_base);
        items.push(it);
    }
    if bar {
        items.push(DisplayItem::Line {
            x1: pad_x * 0.5,
            y1: axis_y,
            x2: width - pad_x * 0.5,
            y2: axis_y,
            width: (size * 0.065).max(1.0),
            color,
        });
    }
    for mut it in db.items {
        translate_item(&mut it, den_x, den_base);
        items.push(it);
    }

    MathBox {
        width,
        asc: (nb.asc - num_base).max(size * 0.85),
        desc: (den_base + db.desc).max(size * 0.45),
        items,
    }
}

fn layout_sqrt(
    index: Option<&MathNode>,
    body: &MathNode,
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let bb = layout_node(body, size, display_mode, color, measurer);
    let idx_box = index.map(|ix| layout_node(ix, size * 0.56, false, color, measurer));
    let hook_w = (size * 0.55).max(8.0);
    let idx_w = idx_box.as_ref().map(|b| (b.width - hook_w * 0.3).max(0.0)).unwrap_or(0.0);
    let body_x = idx_w + hook_w + 2.0;
    let top_y = -(bb.asc + size * 0.16);
    let bot_y = bb.desc * 0.6;
    let stroke = (size * 0.07).max(1.1);
    let width = body_x + bb.width + 3.0;

    let mut items = Vec::new();
    if let Some(ib) = idx_box {
        let ix_base = top_y + ib.asc + (bb.total_height() * 0.12);
        for mut it in ib.items {
            translate_item(&mut it, 0.0, ix_base);
            items.push(it);
        }
    }
    let rx = idx_w;
    items.push(DisplayItem::Polyline {
        points: vec![
            (rx + 1.0, (top_y + bot_y) * 0.55),
            (rx + hook_w * 0.38, bot_y),
            (rx + hook_w * 0.92, top_y),
            (width - 1.0, top_y),
        ],
        width: stroke,
        color,
        closed: false,
        fill: None,
    });
    for mut it in bb.items {
        translate_item(&mut it, body_x, 0.0);
        items.push(it);
    }

    MathBox {
        width,
        asc: -top_y + stroke,
        desc: bb.desc.max(bot_y),
        items,
    }
}

fn is_large_op_node(node: &MathNode) -> bool {
    matches!(node, MathNode::Text { large_op: true, .. })
}

fn layout_script(
    base: &MathNode,
    sup: Option<&MathNode>,
    sub: Option<&MathNode>,
    size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let bb = layout_node(base, size, display_mode, color, measurer);
    let sc_sz = (size * 0.72).max(8.0);
    let sup_b = sup.map(|s| layout_node(s, sc_sz, false, color, measurer));
    let sub_b = sub.map(|s| layout_node(s, sc_sz, false, color, measurer));

    // 显示模式下大型算子上下放置极限
    if display_mode && is_large_op_node(base) {
        let mut w = bb.width;
        if let Some(sb) = &sup_b {
            w = w.max(sb.width);
        }
        if let Some(sb) = &sub_b {
            w = w.max(sb.width);
        }
        let mut items = Vec::new();
        let bx = (w - bb.width) * 0.5;
        for mut it in bb.items {
            translate_item(&mut it, bx, 0.0);
            items.push(it);
        }
        let mut asc = bb.asc;
        let mut desc = bb.desc;
        if let Some(sb) = sup_b {
            let sy = -(bb.asc + sb.desc + 2.0);
            let sx = (w - sb.width) * 0.5;
            asc = -sy + sb.asc;
            for mut it in sb.items {
                translate_item(&mut it, sx, sy);
                items.push(it);
            }
        }
        if let Some(sb) = sub_b {
            let sy = bb.desc + sb.asc + 1.0;
            let sx = (w - sb.width) * 0.5;
            desc = sy + sb.desc;
            for mut it in sb.items {
                translate_item(&mut it, sx, sy);
                items.push(it);
            }
        }
        return MathBox {
            width: w,
            asc,
            desc,
            items,
        };
    }

    let mut items = bb.items;
    let mut max_sc_w = 0.0f32;
    let mut asc = bb.asc;
    let mut desc = bb.desc;
    let sc_x = bb.width + 0.5;

    if let Some(sb) = sup_b {
        let sup_y = -(bb.asc * 0.58).max(size * 0.36);
        max_sc_w = max_sc_w.max(sb.width);
        asc = asc.max(-sup_y + sb.asc);
        for mut it in sb.items {
            translate_item(&mut it, sc_x, sup_y);
            items.push(it);
        }
    }
    if let Some(sb) = sub_b {
        let sub_y = (bb.desc * 0.55).max(size * 0.22);
        max_sc_w = max_sc_w.max(sb.width);
        desc = desc.max(sub_y + sb.desc);
        for mut it in sb.items {
            translate_item(&mut it, sc_x, sub_y);
            items.push(it);
        }
    }

    MathBox {
        width: bb.width + max_sc_w + 1.0,
        asc,
        desc,
        items,
    }
}
