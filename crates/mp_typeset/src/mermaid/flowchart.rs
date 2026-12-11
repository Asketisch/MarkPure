//! 纯 Rust Mermaid `flowchart` / `graph` DAG 布局与矢量绘制。

use super::flow_layout::layout_graph;
pub(crate) use super::flow_layout::draw_dashed_line;
use super::DiagramBox;
use crate::items::TextMeasurer;
use mt_core::theme::ResolvedTheme;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowDir {
    Td,
    Bt,
    Lr,
    Rl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeShape {
    Rect,
    Rounded,
    Diamond,
    Circle,
}

#[derive(Debug, Clone)]
pub struct FlowNode {
    pub id: String,
    pub label: String,
    pub shape: NodeShape,
    pub subgraph: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FlowEdge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub dashed: bool,
    pub arrow: bool,
}

pub fn parse_and_layout(
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let mut dir = FlowDir::Td;
    let mut nodes: Vec<FlowNode> = Vec::new();
    let mut node_idx: HashMap<String, usize> = HashMap::new();
    let mut edges: Vec<FlowEdge> = Vec::new();
    let mut sg_stack: Vec<String> = Vec::new();
    let mut sg_titles: Vec<(String, String)> = Vec::new();

    for (li, raw_line) in src.lines().enumerate() {
        let line = raw_line.split("%%").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if li == 0 || line.starts_with("graph ") || line.starts_with("flowchart ") {
            if let Some(d) = line.split_whitespace().nth(1) {
                dir = match d.to_ascii_uppercase().as_str() {
                    "LR" => FlowDir::Lr,
                    "RL" => FlowDir::Rl,
                    "BT" => FlowDir::Bt,
                    _ => FlowDir::Td,
                };
            }
            if line.starts_with("graph") || line.starts_with("flowchart") {
                continue;
            }
        }
        if let Some(rest) = line.strip_prefix("subgraph ") {
            let (id, title) = if let Some((l, r)) = rest.split_once('[') {
                (l.trim().to_string(), r.trim_end_matches(']').trim().to_string())
            } else {
                let t = rest.trim().to_string();
                (t.clone(), t)
            };
            sg_titles.push((id.clone(), title));
            sg_stack.push(id);
            continue;
        }
        if line == "end" {
            sg_stack.pop();
            continue;
        }
        if line.starts_with("direction ")
            || line.starts_with("classDef ")
            || line.starts_with("class ")
            || line.starts_with("style ")
            || line.starts_with("linkStyle ")
        {
            continue;
        }

        let cur_sg = sg_stack.last().cloned();
        for stmt in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let parts = split_chain(stmt);
            if parts.len() == 1 {
                ensure_node(parts[0].0, &cur_sg, &mut nodes, &mut node_idx);
            } else {
                for w in parts.windows(2) {
                    let from_id = ensure_node(w[0].0, &cur_sg, &mut nodes, &mut node_idx);
                    let to_id = ensure_node(w[1].0, &cur_sg, &mut nodes, &mut node_idx);
                    if let Some(conn) = &w[0].1 {
                        edges.push(FlowEdge {
                            from: from_id,
                            to: to_id,
                            label: conn.label.clone(),
                            dashed: conn.dashed,
                            arrow: conn.arrow,
                        });
                    }
                }
            }
        }
    }

    if nodes.is_empty() {
        return super::fallback_card("Mermaid Flowchart", src, max_width, base_size, theme, measurer);
    }
    layout_graph(&dir, &nodes, &node_idx, &edges, &sg_titles, max_width, base_size, theme, measurer)
}

#[derive(Debug, Clone)]
struct ConnToken {
    label: Option<String>,
    dashed: bool,
    arrow: bool,
}

fn split_chain(stmt: &str) -> Vec<(&str, Option<ConnToken>)> {
    let connectors = [
        ("-.->", true, true),
        ("-.-", true, false),
        ("==>", false, true),
        ("===", false, false),
        ("-->", false, true),
        ("---", false, false),
    ];
    let mut out = Vec::new();
    let mut rest = stmt;
    loop {
        let mut best: Option<(usize, usize, bool, bool)> = None;
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        let mut bracket_depth = 0i32;
        while i < bytes.len() {
            match bytes[i] {
                b'[' | b'(' | b'{' => bracket_depth += 1,
                b']' | b')' | b'}' => bracket_depth = (bracket_depth - 1).max(0),
                _ if bracket_depth == 0 => {
                    for &(pat, dashed, arrow) in &connectors {
                        if rest[i..].starts_with(pat) {
                            best = Some((i, pat.len(), dashed, arrow));
                            break;
                        }
                    }
                    if best.is_some() {
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if let Some((idx, pat_len, dashed, arrow)) = best {
            let lhs = rest[..idx].trim();
            let after = rest[idx + pat_len..].trim_start();
            let (label, next_rest) = if let Some(inner) = after.strip_prefix('|') {
                if let Some(end) = inner.find('|') {
                    (Some(inner[..end].trim().to_string()), inner[end + 1..].trim_start())
                } else {
                    (None, after)
                }
            } else {
                (None, after)
            };
            out.push((lhs, Some(ConnToken { label, dashed, arrow })));
            rest = next_rest;
        } else {
            out.push((rest.trim(), None));
            break;
        }
    }
    out
}

fn parse_node_spec(raw: &str) -> (String, Option<(String, NodeShape)>) {
    let s = raw.trim();
    for (open, close, shape) in [
        ("((", "))", NodeShape::Circle),
        ("([", "])", NodeShape::Rounded),
        ("[[", "]]", NodeShape::Rect),
        ("[", "]", NodeShape::Rect),
        ("(", ")", NodeShape::Rounded),
        ("{", "}", NodeShape::Diamond),
    ] {
        if let Some(op_idx) = s.find(open) {
            let id = s[..op_idx].trim().to_string();
            let after = &s[op_idx + open.len()..];
            if let Some(cl_idx) = after.rfind(close) {
                let lbl = after[..cl_idx].trim().trim_matches('"').to_string();
                if !id.is_empty() {
                    return (id, Some((lbl, shape)));
                }
            }
        }
    }
    let id = s.split_whitespace().next().unwrap_or(s).to_string();
    (id, None)
}

fn ensure_node(
    raw: &str,
    sg: &Option<String>,
    nodes: &mut Vec<FlowNode>,
    map: &mut HashMap<String, usize>,
) -> String {
    let (id, spec) = parse_node_spec(raw);
    if let Some(&idx) = map.get(&id) {
        if let Some((lbl, sh)) = spec {
            nodes[idx].label = lbl;
            nodes[idx].shape = sh;
        }
        if nodes[idx].subgraph.is_none() && sg.is_some() {
            nodes[idx].subgraph = sg.clone();
        }
        return id;
    }
    let idx = nodes.len();
    let (label, shape) = spec.unwrap_or_else(|| (id.clone(), NodeShape::Rect));
    nodes.push(FlowNode {
        id: id.clone(),
        label,
        shape,
        subgraph: sg.clone(),
    });
    map.insert(id.clone(), idx);
    id
}
