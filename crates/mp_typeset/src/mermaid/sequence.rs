//! 纯 Rust Mermaid `sequenceDiagram` 时序图排版与矢量绘制。

use super::flowchart::draw_dashed_line;
use super::{draw_arrowhead, DiagramBox};
use crate::items::{DisplayItem, FontRole, LayoutRect, TextMeasurer};
use mt_core::theme::ResolvedTheme;
use std::collections::HashMap;

enum SeqStep {
    Msg {
        from: usize,
        to: usize,
        text: String,
        dashed: bool,
    },
    Note {
        text: String,
        left_p: usize,
        right_p: usize,
    },
}

pub fn parse_and_layout(
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let mut participants: Vec<(String, String)> = Vec::new();
    let mut p_idx: HashMap<String, usize> = HashMap::new();
    let mut steps: Vec<SeqStep> = Vec::new();

    let mut ensure_p = |id: &str, alias: Option<&str>| -> usize {
        let key = id.trim().to_string();
        if let Some(&ix) = p_idx.get(&key) {
            if let Some(al) = alias {
                participants[ix].1 = al.trim().to_string();
            }
            return ix;
        }
        let ix = participants.len();
        let lbl = alias.unwrap_or(&key).trim().to_string();
        participants.push((key.clone(), lbl));
        p_idx.insert(key, ix);
        ix
    };

    for raw in src.lines() {
        let line = raw.split("%%").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with("sequenceDiagram") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            if let Some((id, alias)) = rest.split_once(" as ") {
                ensure_p(id, Some(alias));
            } else {
                ensure_p(rest, None);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Note ").or_else(|| line.strip_prefix("note ")) {
            if let Some((pos_part, msg)) = rest.split_once(':') {
                let ids: Vec<usize> = pos_part
                    .split([' ', ','])
                    .filter(|w| !w.is_empty() && !matches!(w.to_ascii_lowercase().as_str(), "over" | "left" | "right" | "of"))
                    .map(|w| ensure_p(w, None))
                    .collect();
                if let Some(&first) = ids.first() {
                    let last = *ids.last().unwrap_or(&first);
                    steps.push(SeqStep::Note {
                        text: msg.trim().to_string(),
                        left_p: first.min(last),
                        right_p: first.max(last),
                    });
                }
            }
            continue;
        }
        for (pat, dashed) in [("-->>", true), ("->>", false), ("-->", true), ("->", false)] {
            if let Some((lhs, rhs_all)) = line.split_once(pat) {
                let (rhs, msg) = rhs_all.split_once(':').unwrap_or((rhs_all, ""));
                let u = ensure_p(lhs, None);
                let v = ensure_p(rhs.trim_start_matches(['+', '-']), None);
                steps.push(SeqStep::Msg {
                    from: u,
                    to: v,
                    text: msg.trim().to_string(),
                    dashed,
                });
                break;
            }
        }
    }

    if participants.is_empty() {
        return super::fallback_card("Mermaid Sequence", src, max_width, base_size, theme, measurer);
    }

    let fsz = (base_size * 0.85).clamp(11.0, 14.0);
    let box_h = 34.0f32;
    let pad = 20.0f32;
    let n = participants.len();
    let box_ws: Vec<f32> = participants
        .iter()
        .map(|(_, l)| (measurer.measure_width(l, FontRole::ProseBold, fsz) + 28.0).max(86.0))
        .collect();
    let slot_w = ((max_width - pad * 2.0) / n.max(1) as f32).clamp(110.0, 175.0);
    let mut xs = Vec::with_capacity(n);
    let mut cx = pad + slot_w * 0.5;
    for _ in 0..n {
        xs.push(cx);
        cx += slot_w;
    }

    let top_y = pad;
    let mut cur_y = top_y + box_h + 26.0;
    let step_h = 44.0f32;
    let bot_y = cur_y + (steps.len() as f32) * step_h + 14.0;
    let mut items = Vec::new();

    // 生命线（先绘制在消息线下方）
    for &px in &xs {
        draw_dashed_line(
            &mut items,
            px,
            top_y + box_h,
            px,
            bot_y,
            1.2,
            theme.border,
        );
    }

    // 顶部与底部参与者方框
    for (i, (_, lbl)) in participants.iter().enumerate() {
        let bw = box_ws[i];
        let bx = xs[i] - bw * 0.5;
        for by in [top_y, bot_y] {
            let rect = LayoutRect::new(bx, by, bw, box_h);
            items.push(DisplayItem::FillRect { rect, radius: 6.0, color: theme.bg_secondary });
            items.push(DisplayItem::StrokeRect {
                rect,
                radius: 6.0,
                width: 1.5,
                color: theme.accent,
            });
            let tw = measurer.measure_width(lbl, FontRole::ProseBold, fsz);
            let lh = measurer.line_height(FontRole::ProseBold, fsz);
            items.push(DisplayItem::TextRun {
                x: rect.x + (bw - tw) * 0.5,
                y: rect.y + (box_h - lh) * 0.5,
                height: lh,
                text: lbl.clone(),
                role: FontRole::ProseBold,
                size: fsz,
                color: theme.text,
                underline: false,
                strike: false,
            });
        }
    }

    // 消息箭头与 Note
    for step in &steps {
        match step {
            SeqStep::Msg {
                from,
                to,
                text,
                dashed,
            } => {
                let x1 = xs[*from];
                let x2 = xs[*to];
                let ay = cur_y + 18.0;
                if from == to {
                    let loop_w = 34.0;
                    items.push(DisplayItem::Polyline {
                        points: vec![(x1, ay - 6.0), (x1 + loop_w, ay - 6.0), (x1 + loop_w, ay + 10.0), (x1, ay + 10.0)],
                        width: 1.5,
                        color: theme.text,
                        closed: false,
                        fill: None,
                    });
                    draw_arrowhead(&mut items, x1 + loop_w, ay + 10.0, x1, ay + 10.0, 6.5, theme.text);
                } else if *dashed {
                    draw_dashed_line(&mut items, x1, ay, x2, ay, 1.5, theme.text);
                    draw_arrowhead(&mut items, x1, ay, x2, ay, 7.0, theme.text);
                } else {
                    items.push(DisplayItem::Line {
                        x1,
                        y1: ay,
                        x2,
                        y2: ay,
                        width: 1.5,
                        color: theme.text,
                    });
                    draw_arrowhead(&mut items, x1, ay, x2, ay, 7.0, theme.text);
                }
                if !text.is_empty() {
                    let tw = measurer.measure_width(text, FontRole::Prose, fsz * 0.9);
                    let lx = if from == to {
                        x1 + 8.0
                    } else {
                        (x1 + x2) * 0.5 - tw * 0.5
                    };
                    items.push(DisplayItem::TextRun {
                        x: lx,
                        y: cur_y - 2.0,
                        height: 16.0,
                        text: text.clone(),
                        role: FontRole::Prose,
                        size: fsz * 0.9,
                        color: theme.text,
                        underline: false,
                        strike: false,
                    });
                }
            }
            SeqStep::Note {
                text,
                left_p,
                right_p,
            } => {
                let tw = measurer.measure_width(text, FontRole::Prose, fsz * 0.88) + 18.0;
                let cx = (xs[*left_p] + xs[*right_p]) * 0.5;
                let rect = LayoutRect::new(cx - tw * 0.5, cur_y + 2.0, tw, 24.0);
                items.push(DisplayItem::FillRect {
                    rect,
                    radius: 4.0,
                    color: theme.highlight_bg,
                });
                items.push(DisplayItem::StrokeRect {
                    rect,
                    radius: 4.0,
                    width: 1.0,
                    color: theme.warning_color,
                });
                items.push(DisplayItem::TextRun {
                    x: rect.x + 9.0,
                    y: rect.y + 4.0,
                    height: 16.0,
                    text: text.clone(),
                    role: FontRole::Prose,
                    size: fsz * 0.88,
                    color: theme.text,
                    underline: false,
                    strike: false,
                });
            }
        }
        cur_y += step_h;
    }

    DiagramBox {
        width: pad * 2.0 + (n as f32) * slot_w,
        height: bot_y + box_h + pad,
        items,
        supported: true,
    }
}
