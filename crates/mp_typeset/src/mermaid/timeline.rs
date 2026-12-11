//! 纯 Rust Mermaid `gantt`、`mindmap`、`gitGraph` 矢量布局器。

use super::charts::palette;
use super::DiagramBox;
use crate::items::{DisplayItem, FontRole, LayoutRect, TextMeasurer};
use mt_core::theme::ResolvedTheme;

pub fn layout_gantt(
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    _measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let mut title = String::from("Gantt");
    let mut tasks: Vec<(String, usize, usize, bool)> = Vec::new();
    let mut cursor = 0usize;
    for raw in src.lines().skip(1) {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("dateFormat") || l.starts_with("section ") {
            continue;
        }
        if let Some(t) = l.strip_prefix("title ") {
            title = t.trim().to_string();
            continue;
        }
        if let Some((name, meta)) = l.split_once(':') {
            let done = meta.contains("done");
            let dur = meta
                .split(',')
                .next_back()
                .and_then(|s| s.trim().trim_end_matches(['d', 'h', 'w']).parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 10);
            tasks.push((name.trim().to_string(), cursor, dur, done));
            cursor += dur.saturating_sub(1).max(1);
        }
    }
    let total_units = cursor.max(6) as f32;
    let fsz = (base_size * 0.85).clamp(11.0, 13.5);
    let label_w = 135.0f32;
    let bar_area = (max_width - label_w - 48.0).max(200.0);
    let unit_w = bar_area / total_units;
    let mut items = vec![DisplayItem::TextRun {
        x: 18.0,
        y: 12.0,
        height: 20.0,
        text: title,
        role: FontRole::ProseBold,
        size: fsz * 1.1,
        color: theme.text,
        underline: false,
        strike: false,
    }];
    let mut y = 42.0f32;
    for (name, st, len, done) in tasks {
        items.push(DisplayItem::TextRun {
            x: 18.0,
            y: y + 3.0,
            height: 18.0,
            text: name,
            role: FontRole::Prose,
            size: fsz,
            color: theme.text,
            underline: false,
            strike: false,
        });
        let bx = label_w + st as f32 * unit_w;
        let bar_area_end = label_w + bar_area;
        let bw = (len as f32 * unit_w).max(20.0).min((bar_area_end - bx).max(4.0));
        items.push(DisplayItem::FillRect {
            rect: LayoutRect::new(bx, y + 2.0, bw, 20.0),
            radius: 4.0,
            color: if done { theme.text_secondary.with_alpha(0.6) } else { theme.accent },
        });
        y += 28.0;
    }
    DiagramBox {
        width: label_w + bar_area + 24.0,
        height: (y + 16.0).max(80.0),
        items,
        supported: true,
    }
}

pub fn layout_mindmap(
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let fsz = (base_size * 0.85).clamp(11.0, 14.0);
    let pal = palette(theme);
    let mut items = Vec::new();
    let mut anchors: Vec<(usize, f32, f32)> = Vec::new();
    let mut y = 18.0f32;
    let mut max_r = 240.0f32;
    for raw in src.lines().skip(1) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = raw.chars().take_while(|c| c.is_whitespace()).count() / 2;
        let label = trimmed.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"'));
        let x = 20.0 + (indent as f32) * 44.0;
        let w = measurer.measure_width(label, FontRole::Prose, fsz) + 22.0;
        let rect = LayoutRect::new(x, y, w, 28.0);
        if let Some(&(_, px, py)) = anchors.iter().rev().find(|(d, _, _)| *d < indent) {
            // 连线目标止于子节点左缘外侧，不穿进方框；起点是父节点右侧。
            items.push(DisplayItem::Line {
                x1: px,
                y1: py,
                x2: (x - 6.0).max(px),
                y2: y + 14.0,
                width: 1.5,
                color: pal[indent % pal.len()],
            });
        }
        items.push(DisplayItem::FillRect {
            rect,
            radius: 14.0,
            color: theme.bg_secondary,
        });
        items.push(DisplayItem::StrokeRect {
            rect,
            radius: 14.0,
            width: 1.5,
            color: pal[indent % pal.len()],
        });
        items.push(DisplayItem::TextRun {
            x: x + 11.0,
            y: y + 6.0,
            height: 16.0,
            text: label.to_string(),
            role: FontRole::Prose,
            size: fsz,
            color: theme.text,
            underline: false,
            strike: false,
        });
        anchors.push((indent, rect.right(), y + 14.0));
        max_r = max_r.max(rect.right() + 24.0);
        y += 38.0;
    }
    DiagramBox {
        width: max_r.min(max_width.max(300.0)),
        height: (y + 12.0).max(70.0),
        items,
        supported: true,
    }
}

pub fn layout_gitgraph(
    src: &str,
    _max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
) -> DiagramBox {
    let fsz = (base_size * 0.82).clamp(11.0, 13.0);
    let pal = palette(theme);
    let mut branches = vec![String::from("main")];
    let mut cur_b = 0usize;
    let mut commits: Vec<(usize, String, f32)> = Vec::new();
    let mut x = 36.0f32;
    for raw in src.lines().skip(1) {
        let l = raw.trim();
        if let Some(b) = l.strip_prefix("branch ") {
            let name = b.trim().to_string();
            if !branches.contains(&name) {
                branches.push(name);
            }
            cur_b = branches.iter().position(|x| x == b.trim()).unwrap_or(0);
        } else if let Some(b) = l.strip_prefix("checkout ") {
            if let Some(ix) = branches.iter().position(|x| x == b.trim()) {
                cur_b = ix;
            }
        } else if l.starts_with("commit") {
            let lbl = l.split("id:").nth(1).map(|s| s.trim().trim_matches('"').to_string()).unwrap_or_default();
            commits.push((cur_b, lbl, x));
            x += 48.0;
        } else if l.starts_with("merge ") {
            commits.push((cur_b, "merge".into(), x));
            x += 48.0;
        }
    }
    let mut items = Vec::new();
    for (bi, bname) in branches.iter().enumerate() {
        let by = 28.0 + (bi as f32) * 34.0;
        let col = pal[bi % pal.len()];
        items.push(DisplayItem::Line {
            x1: 24.0,
            y1: by,
            x2: x.max(120.0),
            y2: by,
            width: 2.0,
            color: col,
        });
        items.push(DisplayItem::TextRun {
            x: 12.0,
            y: by - 16.0,
            height: 14.0,
            text: bname.clone(),
            role: FontRole::Mono,
            size: fsz * 0.88,
            color: col,
            underline: false,
            strike: false,
        });
    }
    for (bi, lbl, cx) in &commits {
        let cy = 28.0 + (*bi as f32) * 34.0;
        items.push(DisplayItem::ArcSector {
            cx: *cx,
            cy,
            radius: 6.5,
            start_rad: 0.0,
            sweep_rad: std::f32::consts::TAU,
            fill: theme.bg,
            stroke: Some((2.5, pal[*bi % pal.len()])),
        });
        if !lbl.is_empty() {
            items.push(DisplayItem::TextRun {
                x: *cx - 10.0,
                y: cy + 10.0,
                height: 14.0,
                text: lbl.clone(),
                role: FontRole::Mono,
                size: fsz * 0.8,
                color: theme.text_secondary,
                underline: false,
                strike: false,
            });
        }
    }
    DiagramBox {
        width: (x + 28.0).max(200.0),
        height: 44.0 + (branches.len() as f32) * 34.0,
        items,
        supported: true,
    }
}
