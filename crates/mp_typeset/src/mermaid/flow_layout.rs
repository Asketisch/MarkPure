//! 纯 Rust Mermaid `flowchart` / `graph` DAG 坐标分配与矢量绘图实现。

use super::flowchart::{FlowDir, FlowEdge, FlowNode, NodeShape};
use super::{draw_arrowhead, DiagramBox};
use crate::items::{DisplayItem, FontRole, LayoutRect, TextMeasurer};
use mt_core::theme::{ResolvedTheme, RgbaColor};
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_graph(
    dir: &FlowDir,
    nodes: &[FlowNode],
    node_idx: &HashMap<String, usize>,
    edges: &[FlowEdge],
    sg_titles: &[(String, String)],
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let n = nodes.len();
    let fsz = (base_size * 0.85).clamp(11.0, 14.0);
    let mut adj = vec![Vec::<usize>::new(); n];
    for e in edges {
        if let (Some(&u), Some(&v)) = (node_idx.get(&e.from), node_idx.get(&e.to))
            && u != v
        {
            adj[u].push(v);
        }
    }

    let mut state = vec![0u8; n];
    let mut dag_edges: Vec<(usize, usize)> = Vec::new();
    for start in 0..n {
        if state[start] == 0 {
            dfs_acyclic(start, &adj, &mut state, &mut dag_edges);
        }
    }
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for &(u, v) in &dag_edges {
            if rank[v] < rank[u] + 1 {
                rank[v] = rank[u] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let max_rank = rank.iter().copied().max().unwrap_or(0);
    let mut layers = vec![Vec::<usize>::new(); max_rank + 1];
    for i in 0..n {
        layers[rank[i]].push(i);
    }

    let mut pos_in_layer = vec![0usize; n];
    for layer in &layers {
        for (p, &u) in layer.iter().enumerate() {
            pos_in_layer[u] = p;
        }
    }
    for _ in 0..2 {
        for layer in layers.iter_mut().skip(1) {
            layer.sort_by(|&a, &b| {
                let score = |node: usize| -> f32 {
                    let mut sum = 0.0;
                    let mut cnt = 0.0;
                    for &(u, v) in &dag_edges {
                        if v == node {
                            sum += pos_in_layer[u] as f32;
                            cnt += 1.0;
                        }
                    }
                    if cnt > 0.0 { sum / cnt } else { pos_in_layer[node] as f32 }
                };
                score(a).total_cmp(&score(b))
            });
            for (p, &u) in layer.iter().enumerate() {
                pos_in_layer[u] = p;
            }
        }
    }

    let sizes: Vec<(f32, f32)> = nodes
        .iter()
        .map(|nd| {
            let tw = measurer.measure_width(&nd.label, FontRole::Prose, fsz);
            match nd.shape {
                NodeShape::Diamond => ((tw + 36.0).max(68.0), 48.0),
                NodeShape::Circle => {
                    let d = (tw + 20.0).max(44.0);
                    (d, d)
                }
                _ => ((tw + 28.0).clamp(64.0, 220.0), 36.0),
            }
        })
        .collect();

    let pad = 22.0f32;
    let gap_main = 46.0f32;
    let gap_cross = 26.0f32;
    let horiz = matches!(dir, FlowDir::Lr | FlowDir::Rl);
    let reverse = matches!(dir, FlowDir::Bt | FlowDir::Rl);
    let mut rects = vec![LayoutRect::default(); n];
    let layer_iter: Vec<usize> = if reverse {
        (0..=max_rank).rev().collect()
    } else {
        (0..=max_rank).collect()
    };

    if !horiz {
        let layer_widths: Vec<f32> = layers
            .iter()
            .map(|l| {
                l.iter().map(|&u| sizes[u].0).sum::<f32>()
                    + gap_cross * (l.len().saturating_sub(1) as f32)
            })
            .collect();
        let canvas_w = layer_widths.iter().copied().fold(200.0f32, f32::max).max(max_width * 0.45);
        let mut y = pad + if sg_titles.is_empty() { 0.0 } else { 18.0 };
        for r in layer_iter {
            let l = &layers[r];
            let lw = layer_widths[r];
            let mut x = pad + (canvas_w - lw) * 0.5;
            let row_h = l.iter().map(|&u| sizes[u].1).fold(36.0f32, f32::max);
            for &u in l {
                let (w, h) = sizes[u];
                rects[u] = LayoutRect::new(x, y + (row_h - h) * 0.5, w, h);
                x += w + gap_cross;
            }
            y += row_h + gap_main;
        }
    } else {
        let layer_heights: Vec<f32> = layers
            .iter()
            .map(|l| {
                l.iter().map(|&u| sizes[u].1).sum::<f32>()
                    + gap_cross * (l.len().saturating_sub(1) as f32)
            })
            .collect();
        let canvas_h = layer_heights.iter().copied().fold(48.0f32, f32::max);
        let mut x = pad;
        for r in layer_iter {
            let l = &layers[r];
            let lh = layer_heights[r];
            let mut y = pad + (canvas_h - lh) * 0.5;
            let col_w = l.iter().map(|&u| sizes[u].0).fold(64.0f32, f32::max);
            for &u in l {
                let (w, h) = sizes[u];
                rects[u] = LayoutRect::new(x + (col_w - w) * 0.5, y, w, h);
                y += h + gap_cross;
            }
            x += col_w + gap_main;
        }
    }

    let mut items = Vec::new();
    for (sg_id, sg_title) in sg_titles {
        let members: Vec<LayoutRect> = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, nd)| (nd.subgraph.as_ref() == Some(sg_id)).then_some(rects[i]))
            .collect();
        if let Some(first) = members.first() {
            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                (first.x, first.y, first.right(), first.bottom());
            for r in &members[1..] {
                min_x = min_x.min(r.x);
                min_y = min_y.min(r.y);
                max_x = max_x.max(r.right());
                max_y = max_y.max(r.bottom());
            }
            let box_rect = LayoutRect::new(min_x - 12.0, min_y - 24.0, max_x - min_x + 24.0, max_y - min_y + 36.0);
            items.push(DisplayItem::FillRect { rect: box_rect, radius: 8.0, color: theme.bg_secondary.with_alpha(0.65) });
            items.push(DisplayItem::StrokeRect { rect: box_rect, radius: 8.0, width: 1.0, color: theme.border });
            items.push(DisplayItem::TextRun {
                x: box_rect.x + 8.0, y: box_rect.y + 4.0, height: 16.0, text: sg_title.clone(),
                role: FontRole::ProseBold, size: fsz * 0.9, color: theme.text_secondary, underline: false, strike: false,
            });
        }
    }

    for e in edges {
        let (Some(&u), Some(&v)) = (node_idx.get(&e.from), node_idx.get(&e.to)) else { continue; };
        let (ru, rv) = (rects[u], rects[v]);
        let (x1, y1, x2, y2) = if !horiz {
            if ru.y <= rv.y { (ru.x + ru.w * 0.5, ru.bottom(), rv.x + rv.w * 0.5, rv.y) }
            else { (ru.x + ru.w * 0.5, ru.y, rv.x + rv.w * 0.5, rv.bottom()) }
        } else if ru.x <= rv.x {
            (ru.right(), ru.y + ru.h * 0.5, rv.x, rv.y + rv.h * 0.5)
        } else {
            (ru.x, ru.y + ru.h * 0.5, rv.right(), rv.y + rv.h * 0.5)
        };
        let edge_col = theme.text_secondary;
        if e.dashed {
            draw_dashed_line(&mut items, x1, y1, x2, y2, 1.5, edge_col);
        } else {
            items.push(DisplayItem::Line { x1, y1, x2, y2, width: 1.5, color: edge_col });
        }
        if e.arrow {
            draw_arrowhead(&mut items, x1, y1, x2, y2, 7.0, edge_col);
        }
        if let Some(lbl) = &e.label {
            let lw = measurer.measure_width(lbl, FontRole::Prose, fsz * 0.85) + 10.0;
            let (mx, my) = ((x1 + x2) * 0.5, (y1 + y2) * 0.5);
            items.push(DisplayItem::FillRect { rect: LayoutRect::new(mx - lw * 0.5, my - 9.0, lw, 18.0), radius: 4.0, color: theme.bg });
            items.push(DisplayItem::TextRun {
                x: mx - lw * 0.5 + 5.0, y: my - 8.0, height: 16.0, text: lbl.clone(),
                role: FontRole::Prose, size: fsz * 0.85, color: theme.text_secondary, underline: false, strike: false,
            });
        }
    }

    let (fill, stroke) = (theme.bg_secondary, theme.accent);
    for (i, nd) in nodes.iter().enumerate() {
        let r = rects[i];
        match nd.shape {
            NodeShape::Diamond => {
                let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                items.push(DisplayItem::Polyline {
                    points: vec![(cx, r.y), (r.right(), cy), (cx, r.bottom()), (r.x, cy)],
                    width: 1.5, color: stroke, closed: true, fill: Some(fill),
                });
            }
            NodeShape::Circle => {
                let rad = r.w.min(r.h) * 0.5;
                items.push(DisplayItem::ArcSector {
                    cx: r.x + r.w * 0.5, cy: r.y + r.h * 0.5, radius: rad, start_rad: 0.0,
                    sweep_rad: std::f32::consts::TAU, fill, stroke: Some((1.5, stroke)),
                });
            }
            NodeShape::Rounded | NodeShape::Rect => {
                let rad = if nd.shape == NodeShape::Rounded { r.h * 0.45 } else { 6.0 };
                items.push(DisplayItem::FillRect { rect: r, radius: rad, color: fill });
                items.push(DisplayItem::StrokeRect { rect: r, radius: rad, width: 1.5, color: stroke });
            }
        }
        let tw = measurer.measure_width(&nd.label, FontRole::Prose, fsz);
        let lh = measurer.line_height(FontRole::Prose, fsz);
        items.push(DisplayItem::TextRun {
            x: r.x + (r.w - tw) * 0.5, y: r.y + (r.h - lh) * 0.5, height: lh, text: nd.label.clone(),
            role: FontRole::Prose, size: fsz, color: theme.text, underline: false, strike: false,
        });
    }

    let max_x = rects.iter().map(|r| r.right()).fold(200.0f32, f32::max) + pad;
    let max_y = rects.iter().map(|r| r.bottom()).fold(80.0f32, f32::max) + pad;
    DiagramBox { width: max_x, height: max_y, items, supported: true }
}

fn dfs_acyclic(u: usize, adj: &[Vec<usize>], state: &mut [u8], dag_edges: &mut Vec<(usize, usize)>) {
    state[u] = 1;
    for &v in &adj[u] {
        if state[v] == 1 {
            dag_edges.push((v, u));
        } else {
            dag_edges.push((u, v));
            if state[v] == 0 {
                dfs_acyclic(v, adj, state, dag_edges);
            }
        }
    }
    state[u] = 2;
}

pub(crate) fn draw_dashed_line(
    items: &mut Vec<DisplayItem>,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: f32,
    color: RgbaColor,
) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 1.0 {
        return;
    }
    let (step, dash) = (8.0f32, 5.0f32);
    let mut t = 0.0f32;
    while t < dist {
        let t_end = (t + dash).min(dist);
        let (a, b) = (t / dist, t_end / dist);
        items.push(DisplayItem::Line {
            x1: x1 + dx * a, y1: y1 + dy * a, x2: x1 + dx * b, y2: y1 + dy * b, width, color,
        });
        t += step;
    }
}
