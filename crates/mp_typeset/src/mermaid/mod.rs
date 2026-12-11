//! 纯 Rust Mermaid 矢量排版入口与 SVG 序列化器（供编辑器与 PDF/Word 导出共享）。

pub mod charts;
pub mod flow_layout;
pub mod flowchart;
pub mod sequence;
pub mod timeline;

use crate::items::{DisplayItem, FontRole, LayoutRect, TextMeasurer};
use mt_core::theme::{ResolvedTheme, RgbaColor};

/// 排好版的 Mermaid 图表盒子。
#[derive(Debug, Clone)]
pub struct DiagramBox {
    pub width: f32,
    pub height: f32,
    pub items: Vec<DisplayItem>,
    pub supported: bool,
}

/// 根据 Mermaid 源码首行关键字分发到对应纯 Rust 图表布局器。
pub fn layout_mermaid(
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let first = src
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))
        .unwrap_or("")
        .to_ascii_lowercase();

    if first.starts_with("flowchart") || first.starts_with("graph") {
        flowchart::parse_and_layout(src, max_width, base_size, theme, measurer)
    } else if first.starts_with("sequencediagram") {
        sequence::parse_and_layout(src, max_width, base_size, theme, measurer)
    } else if first.starts_with("pie") {
        charts::layout_pie(src, max_width, base_size, theme, measurer)
    } else if first.starts_with("classdiagram") {
        charts::layout_class_or_er(false, src, max_width, base_size, theme, measurer)
    } else if first.starts_with("erdiagram") {
        charts::layout_class_or_er(true, src, max_width, base_size, theme, measurer)
    } else if first.starts_with("gantt") {
        timeline::layout_gantt(src, max_width, base_size, theme, measurer)
    } else if first.starts_with("mindmap") {
        timeline::layout_mindmap(src, max_width, base_size, theme, measurer)
    } else if first.starts_with("gitgraph") {
        timeline::layout_gitgraph(src, max_width, base_size, theme)
    } else {
        fallback_card("Mermaid Diagram", src, max_width, base_size, theme, measurer)
    }
}

pub(crate) fn fallback_card(
    title: &str,
    src: &str,
    max_width: f32,
    base_size: f32,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> DiagramBox {
    let w = max_width.max(240.0);
    let preview: Vec<&str> = src.lines().take(6).collect();
    let lh = measurer.line_height(FontRole::Mono, base_size * 0.85);
    let h = 40.0 + (preview.len().max(1) as f32) * lh;
    let rect = LayoutRect::new(0.0, 0.0, w, h);
    let mut items = vec![
        DisplayItem::FillRect { rect, radius: 8.0, color: theme.code_block_bg },
        DisplayItem::StrokeRect { rect, radius: 8.0, width: 1.0, color: theme.border },
        DisplayItem::TextRun {
            x: 14.0,
            y: 10.0,
            height: 18.0,
            text: title.to_string(),
            role: FontRole::ProseBold,
            size: base_size * 0.9,
            color: theme.text_secondary,
            underline: false,
            strike: false,
        },
    ];
    for (i, line) in preview.into_iter().enumerate() {
        items.push(DisplayItem::TextRun {
            x: 14.0,
            y: 34.0 + i as f32 * lh,
            height: lh,
            text: line.to_string(),
            role: FontRole::Mono,
            size: base_size * 0.85,
            color: theme.text,
            underline: false,
            strike: false,
        });
    }
    DiagramBox { width: w, height: h, items, supported: false }
}

pub(crate) fn draw_arrowhead(
    items: &mut Vec<DisplayItem>,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    size: f32,
    color: RgbaColor,
) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let back_x = x2 - ux * size;
    let back_y = y2 - uy * size;
    items.push(DisplayItem::Polyline {
        points: vec![
            (x2, y2),
            (back_x + px * size * 0.55, back_y + py * size * 0.55),
            (back_x - px * size * 0.55, back_y - py * size * 0.55),
        ],
        width: 1.0,
        color,
        closed: true,
        fill: Some(color),
    });
}

/// 将 `DiagramBox` 转换为标准 SVG 字符串（供无头 PDF/Word 导出及矢量缩放预览使用）。
pub fn diagram_to_svg(diag: &DiagramBox, bg: Option<RgbaColor>) -> String {
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.1}\" height=\"{:.1}\" viewBox=\"0 0 {:.1} {:.1}\">\n",
        diag.width, diag.height, diag.width, diag.height
    );
    if let Some(c) = bg {
        out.push_str(&format!(
            "  <rect width=\"100%\" height=\"100%\" rx=\"8\" fill=\"{}\" />\n",
            svg_color(c)
        ));
    }
    for item in &diag.items {
        match item {
            DisplayItem::FillRect { rect, radius, color } => out.push_str(&format!(
                "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />\n",
                rect.x, rect.y, rect.w, rect.h, radius, svg_color(*color)
            )),
            DisplayItem::StrokeRect { rect, radius, width, color } => out.push_str(&format!(
                "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" />\n",
                rect.x, rect.y, rect.w, rect.h, radius, svg_color(*color), width
            )),
            DisplayItem::Line { x1, y1, x2, y2, width, color } => out.push_str(&format!(
                "  <line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" />\n",
                x1, y1, x2, y2, svg_color(*color), width
            )),
            DisplayItem::Polyline { points, width, color, closed, fill } => {
                let pts: Vec<String> = points.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
                let tag = if *closed { "polygon" } else { "polyline" };
                let f = fill.map(svg_color).unwrap_or_else(|| "none".into());
                out.push_str(&format!(
                    "  <{tag} points=\"{}\" fill=\"{f}\" stroke=\"{}\" stroke-width=\"{:.1}\" />\n",
                    pts.join(" "),
                    svg_color(*color),
                    width
                ));
            }
            DisplayItem::ArcSector { cx, cy, radius, start_rad, sweep_rad, fill, stroke } => {
                if *sweep_rad >= std::f32::consts::TAU - 0.01 {
                    let (sw, sc) = stroke.unwrap_or((0.0, RgbaColor::new(0, 0, 0, 0)));
                    out.push_str(&format!(
                        "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{sw:.1}\" />\n",
                        svg_color(*fill), svg_color(sc)
                    ));
                } else {
                    let x1 = cx + radius * start_rad.cos();
                    let y1 = cy + radius * start_rad.sin();
                    let x2 = cx + radius * (start_rad + sweep_rad).cos();
                    let y2 = cy + radius * (start_rad + sweep_rad).sin();
                    let large = if *sweep_rad > std::f32::consts::PI { 1 } else { 0 };
                    out.push_str(&format!(
                        "  <path d=\"M{cx:.1},{cy:.1} L{x1:.1},{y1:.1} A{radius:.1},{radius:.1} 0 {large},1 {x2:.1},{y2:.1} Z\" fill=\"{}\" />\n",
                        svg_color(*fill)
                    ));
                }
            }
            DisplayItem::TextRun { x, y, text, size, color, .. } => {
                let esc = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                out.push_str(&format!(
                    "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{:.1}\" fill=\"{}\" font-family=\"sans-serif\">{esc}</text>\n",
                    x, y + size * 0.9, size, svg_color(*color)
                ));
            }
            DisplayItem::ImageBox { .. } => {}
        }
    }
    out.push_str("</svg>\n");
    out
}

fn svg_color(c: RgbaColor) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!("rgba({},{},{},{:.2})", c.r, c.g, c.b, c.a as f32 / 255.0)
    }
}
