//! 纯 Rust Mermaid `pie`、`classDiagram`、`erDiagram`、`gantt`、`mindmap`、`gitGraph` 布局与矢量绘制。

use super::{draw_arrowhead, DiagramBox};
use crate::items::{DisplayItem, FontRole, LayoutRect, TextMeasurer};
use mt_core::theme::{ResolvedTheme, RgbaColor};
use std::collections::HashMap;

pub(crate) fn palette(theme: &ResolvedTheme) -> [RgbaColor; 6] {
    [
        theme.accent,
        RgbaColor::rgb(0x2e, 0xa0, 0x43),
        theme.warning_color,
        RgbaColor::rgb(0x82, 0x50, 0xdf),
        theme.error_color,
        RgbaColor::rgb(0x0a, 0x84, 0xff),
    ]
}

pub fn layout_pie(
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let mut title = String::new();
    let mut slices: Vec<(String, f32)> = Vec::new();
    for raw in src.lines() {
        let line = raw.trim();
        if let Some(t) = line.strip_prefix("title ") {
            title = t.trim().to_string();
        } else if line.starts_with('"')
            && let Some((lbl, num_part)) = line.split_once(':')
        {
            let name = lbl.trim().trim_matches('"').to_string();
            if let Ok(v) = num_part.trim().parse::<f32>()
                && v > 0.0
            {
                slices.push((name, v));
            }
        }
    }
    if slices.is_empty() {
        return super::fallback_card("Mermaid Pie", src, max_width, base_size, theme, measurer);
    }

    let total: f32 = slices.iter().map(|s| s.1).sum();
    let fsz = (base_size * 0.85).clamp(11.0, 14.0);
    let pal = palette(theme);
    let r = 68.0f32;
    let cx = 28.0 + r;
    let title_h = if title.is_empty() { 0.0 } else { 26.0 };
    let cy = 22.0 + title_h + r;

    let mut items = Vec::new();
    if !title.is_empty() {
        items.push(DisplayItem::TextRun {
            x: 24.0,
            y: 14.0,
            height: 22.0,
            text: title,
            role: FontRole::ProseBold,
            size: fsz * 1.1,
            color: theme.text,
            underline: false,
            strike: false,
        });
    }

    let mut angle = -std::f32::consts::FRAC_PI_2;
    let legend_x = cx + r + 32.0;
    let mut legend_y = 28.0 + title_h;
    for (i, (name, val)) in slices.iter().enumerate() {
        let sweep = (*val / total) * std::f32::consts::TAU;
        let col = pal[i % pal.len()];
        items.push(DisplayItem::ArcSector {
            cx,
            cy,
            radius: r,
            start_rad: angle,
            sweep_rad: sweep,
            fill: col,
            stroke: Some((1.5, theme.bg)),
        });
        angle += sweep;

        items.push(DisplayItem::FillRect {
            rect: LayoutRect::new(legend_x, legend_y + 2.0, 12.0, 12.0),
            radius: 3.0,
            color: col,
        });
        let pct = (*val / total) * 100.0;
        let txt = format!("{name} ({pct:.1}%)");
        items.push(DisplayItem::TextRun {
            x: legend_x + 20.0,
            y: legend_y,
            height: 18.0,
            text: txt,
            role: FontRole::Prose,
            size: fsz,
            color: theme.text,
            underline: false,
            strike: false,
        });
        legend_y += 22.0;
    }

    DiagramBox {
        width: (legend_x + 210.0).min(max_width.max(360.0)),
        height: (cy + r + 24.0).max(legend_y + 18.0),
        items,
        supported: true,
    }
}

fn ensure_card(
    cards: &mut Vec<(String, Vec<String>)>,
    card_idx: &mut HashMap<String, usize>,
    name: &str,
) -> usize {
    let k = name.trim().to_string();
    if let Some(&i) = card_idx.get(&k) {
        return i;
    }
    let i = cards.len();
    cards.push((k.clone(), Vec::new()));
    card_idx.insert(k, i);
    i
}

pub fn layout_class_or_er(
    is_er: bool,
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let mut cards: Vec<(String, Vec<String>)> = Vec::new();
    let mut card_idx: HashMap<String, usize> = HashMap::new();
    let mut links: Vec<(usize, usize, String)> = Vec::new();
    let mut cur_card: Option<usize> = None;

    for raw in src.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if line == "}" {
            cur_card = None;
            continue;
        }
        if let Some(ci) = cur_card {
            cards[ci].1.push(line.to_string());
            continue;
        }
        if let Some(name) = line.strip_prefix("class ").or(is_er.then_some(line))
            && line.ends_with('{')
        {
            let cname = name.trim_end_matches('{').trim();
            cur_card = Some(ensure_card(&mut cards, &mut card_idx, cname));
            continue;
        }
        if let Some((lhs, rest)) = line.split_once(':') {
            let parts: Vec<&str> = lhs.split_whitespace().collect();
            if parts.len() >= 3 {
                let u = ensure_card(&mut cards, &mut card_idx, parts[0]);
                let v = ensure_card(&mut cards, &mut card_idx, parts[parts.len() - 1]);
                links.push((u, v, rest.trim().to_string()));
                continue;
            }
            if parts.len() == 1 && !is_er {
                let u = ensure_card(&mut cards, &mut card_idx, parts[0]);
                cards[u].1.push(rest.trim().to_string());
                continue;
            }
        }
        for op in ["<|--", "--|>", "*--", "o--", "-->", "..>", "--"] {
            if let Some((a, b)) = line.split_once(op) {
                let u = ensure_card(&mut cards, &mut card_idx, a);
                let v = ensure_card(&mut cards, &mut card_idx, b);
                links.push((u, v, op.to_string()));
                break;
            }
        }
    }

    if cards.is_empty() {
        return super::fallback_card(
            if is_er { "Mermaid ER" } else { "Mermaid Class" },
            src,
            max_width,
            base_size,
            theme,
            measurer,
        );
    }

    let fsz = (base_size * 0.82).clamp(10.5, 13.5);
    let cols = 2usize.max(((max_width / 220.0).floor() as usize).min(3));
    let mut items = Vec::new();
    let mut rects = Vec::with_capacity(cards.len());
    let mut x = 20.0f32;
    let mut y = 20.0f32;
    let mut row_max_h = 0.0f32;

    for (i, (title, fields)) in cards.iter().enumerate() {
        if i > 0 && i % cols == 0 {
            x = 20.0;
            y += row_max_h + 44.0;
            row_max_h = 0.0;
        }
        let mut w = measurer.measure_width(title, FontRole::ProseBold, fsz) + 32.0;
        for f in fields {
            w = w.max(measurer.measure_width(f, FontRole::Mono, fsz * 0.9) + 24.0);
        }
        w = w.clamp(120.0, 230.0);
        let h = 28.0 + (fields.len().max(1) as f32) * 18.0 + 8.0;
        let rect = LayoutRect::new(x, y, w, h);
        rects.push(rect);
        x += w + 38.0;
        row_max_h = row_max_h.max(h);
    }

    for (u, v, lbl) in &links {
        let ru = rects[*u];
        let rv = rects[*v];
        let x1 = ru.x + ru.w * 0.5;
        let y1 = ru.y + ru.h * 0.5;
        let x2 = rv.x + rv.w * 0.5;
        let y2 = rv.y + rv.h * 0.5;
        items.push(DisplayItem::Line { x1, y1, x2, y2, width: 1.4, color: theme.text_secondary });
        draw_arrowhead(&mut items, x1, y1, x2, y2, 6.5, theme.text_secondary);
        if !lbl.is_empty() {
            items.push(DisplayItem::TextRun {
                x: (x1 + x2) * 0.5 - 12.0,
                y: (y1 + y2) * 0.5 - 9.0,
                height: 16.0,
                text: lbl.clone(),
                role: FontRole::Prose,
                size: fsz * 0.85,
                color: theme.text_secondary,
                underline: false,
                strike: false,
            });
        }
    }

    for (i, (title, fields)) in cards.iter().enumerate() {
        let r = rects[i];
        items.push(DisplayItem::FillRect { rect: r, radius: 6.0, color: theme.bg_secondary });
        items.push(DisplayItem::StrokeRect { rect: r, radius: 6.0, width: 1.5, color: theme.accent });
        items.push(DisplayItem::TextRun {
            x: r.x + 10.0,
            y: r.y + 6.0,
            height: 18.0,
            text: title.clone(),
            role: FontRole::ProseBold,
            size: fsz,
            color: theme.text,
            underline: false,
            strike: false,
        });
        items.push(DisplayItem::Line {
            x1: r.x,
            y1: r.y + 26.0,
            x2: r.right(),
            y2: r.y + 26.0,
            width: 1.0,
            color: theme.border,
        });
        for (fi, f) in fields.iter().enumerate() {
            items.push(DisplayItem::TextRun {
                x: r.x + 10.0,
                y: r.y + 30.0 + fi as f32 * 18.0,
                height: 16.0,
                text: f.clone(),
                role: FontRole::Mono,
                size: fsz * 0.88,
                color: theme.text_secondary,
                underline: false,
                strike: false,
            });
        }
    }

    let max_x = rects.iter().map(|r| r.right()).fold(240.0f32, f32::max) + 20.0;
    let max_y = rects.iter().map(|r| r.bottom()).fold(80.0f32, f32::max) + 20.0;
    DiagramBox { width: max_x, height: max_y, items, supported: true }
}
