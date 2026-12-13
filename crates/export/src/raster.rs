//! 纯 Rust 离屏光栅化引擎（`tiny-skia` + `cosmic-text`）：
//! 把 `mp_typeset::DisplayItem` 精确绘制成 RGBA 像素缓冲并编码为 PNG。

use cosmic_text::{
    Attrs, Buffer, Color as CosmicColor, Family, FontSystem, Metrics, Shaping, Style, SwashCache,
    Weight,
};
use image::{ImageBuffer, Rgba};
use mp_typeset::{DisplayItem, FontRole, TextMeasurer};
use mt_core::theme::RgbaColor;
use tiny_skia::{
    Color as SkiaColor, FillRule, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Rect,
    Stroke, Transform,
};

/// 具名等宽字体候选，按各平台常见默认字体排序。
///
/// 等宽文本**不能**用泛型 `Family::Monospace`：cosmic-text 在它遇到中文等回退
/// 字形时会给出无穷步进——整行宽度变成 `inf`，排版把其后的文字全部推到画布外，
/// 落盘时整数溢出（debug 下直接 panic）。具名字体走普通回退，步进正常。
const MONO_CANDIDATES: &[&str] = &[
    "Menlo",
    "SF Mono",
    "Monaco",
    "Consolas",
    "Cascadia Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
    "Ubuntu Mono",
    "Courier New",
];

/// 解析一台机器上真实存在的具名等宽字体。
fn pick_monospace_family(font_system: &FontSystem) -> String {
    let mut first_regular = None;
    for face in font_system.db().faces() {
        if !face.monospaced {
            continue;
        }
        let Some((name, _)) = face.families.first() else {
            continue;
        };
        // 兜底不取点阵字体：它们的度量不可靠。
        let regular = !name.to_ascii_lowercase().contains("bitmap");
        if first_regular.is_none() && regular {
            first_regular = Some(name.clone());
        }
        if MONO_CANDIDATES.iter().any(|c| name.eq_ignore_ascii_case(c)) {
            return name.clone();
        }
    }
    first_regular.unwrap_or_else(|| "Monospace".to_string())
}

/// 基于 `cosmic-text` 的离屏文字度宽器，使 PNG 导出与排版布局保持一致。
pub struct CosmicMeasurer {
    pub font_system: FontSystem,
    /// 等宽文本实际使用的具名字体（见 `MONO_CANDIDATES`）。
    mono_family: String,
}

impl CosmicMeasurer {
    pub fn new() -> Self {
        let font_system = FontSystem::new();
        let mono_family = pick_monospace_family(&font_system);
        Self { font_system, mono_family }
    }
}

impl Default for CosmicMeasurer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasurer for CosmicMeasurer {
    fn measure_width(&mut self, text: &str, role: FontRole, size: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let clean = text.replace('\n', " ");
        let sz = size.max(6.0);
        let lh = self.line_height(role, sz);
        let mut buf = Buffer::new(&mut self.font_system, Metrics::new(sz, lh));
        let mut bw = buf.borrow_with(&mut self.font_system);
        bw.set_size(None, None);
        bw.set_text(&clean, &role_to_attrs(role, &self.mono_family), Shaping::Advanced, None);
        bw.shape_until_scroll(false);
        let width = bw.layout_runs().map(|r| r.line_w).fold(0.0_f32, f32::max);
        // 度量必须有限：无穷会沿排版一路传播，把后续文字全部推出画布。
        if width.is_finite() {
            width
        } else {
            clean.chars().count() as f32 * sz
        }
    }

    fn line_height(&mut self, _role: FontRole, size: f32) -> f32 {
        (size * 1.52).round().max(size + 5.0)
    }
}

fn role_to_attrs<'a>(role: FontRole, mono_family: &'a str) -> Attrs<'a> {
    let base = Attrs::new();
    match role {
        FontRole::Prose => base.family(Family::SansSerif),
        FontRole::ProseBold => base.family(Family::SansSerif).weight(Weight::BOLD),
        FontRole::ProseItalic | FontRole::Math => {
            base.family(Family::Serif).style(Style::Italic)
        }
        FontRole::ProseBoldItalic => base
            .family(Family::SansSerif)
            .weight(Weight::BOLD)
            .style(Style::Italic),
        FontRole::Mono => base.family(Family::Name(mono_family)),
    }
}

/// 将多组 `DisplayItem`（按 `(items, origin_x, origin_y)` 偏移）离屏光栅化为 PNG 字节流。
pub fn render_item_groups_to_png(
    width_logical: f32,
    height_logical: f32,
    scale: f32,
    bg: RgbaColor,
    groups: &[(&[DisplayItem], f32, f32)],
    measurer: &mut CosmicMeasurer,
) -> Result<Vec<u8>, String> {
    let scale = scale.clamp(1.0, 3.0);
    let w_px = (width_logical * scale).ceil().clamp(16.0, 8192.0) as u32;
    let h_px = (height_logical * scale).ceil().clamp(16.0, 16384.0) as u32;
    let mut pixmap = Pixmap::new(w_px, h_px)
        .ok_or_else(|| format!("failed to allocate {w_px}x{h_px} pixmap"))?;
    pixmap.fill(SkiaColor::from_rgba8(bg.r, bg.g, bg.b, bg.a));

    let mut cache = SwashCache::new();
    for &(items, ox, oy) in groups {
        for item in items {
            paint_display_item(
                item,
                ox,
                oy,
                scale,
                &mut pixmap,
                &mut measurer.font_system,
                &measurer.mono_family,
                &mut cache,
            );
        }
    }
    encode_pixmap_png(&pixmap)
}

fn encode_pixmap_png(pixmap: &Pixmap) -> Result<Vec<u8>, String> {
    let w = pixmap.width();
    let h = pixmap.height();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, rgba)
        .ok_or_else(|| "invalid RGBA buffer size".to_string())?;
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| format!("encode PNG failed: {e}"))?;
    Ok(out)
}

fn paint_from_rgba(c: RgbaColor) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.r, c.g, c.b, c.a);
    p.anti_alias = true;
    p
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.5 {
        return Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    const K: f32 = 0.5522848;
    let c = r * K;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + c, y, x + w, y + r - c, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + c, x + w - r + c, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - c, y + h, x, y + h - r + c, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn paint_display_item(
    item: &DisplayItem,
    ox: f32,
    oy: f32,
    scale: f32,
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    mono_family: &str,
    cache: &mut SwashCache,
) {
    match item {
        DisplayItem::FillRect { rect, radius, color } => {
            if let Some(path) = rounded_rect_path(
                (ox + rect.x) * scale,
                (oy + rect.y) * scale,
                rect.w * scale,
                rect.h * scale,
                radius * scale,
            ) {
                pixmap.fill_path(&path, &paint_from_rgba(*color), FillRule::Winding, Transform::identity(), None);
            }
        }
        DisplayItem::StrokeRect { rect, radius, width, color } => {
            if let Some(path) = rounded_rect_path(
                (ox + rect.x) * scale,
                (oy + rect.y) * scale,
                rect.w * scale,
                rect.h * scale,
                radius * scale,
            ) {
                let stroke = Stroke { width: (*width * scale).max(0.5), ..Stroke::default() };
                pixmap.stroke_path(&path, &paint_from_rgba(*color), &stroke, Transform::identity(), None);
            }
        }
        DisplayItem::Line { x1, y1, x2, y2, width, color } => {
            let mut pb = PathBuilder::new();
            pb.move_to((ox + *x1) * scale, (oy + *y1) * scale);
            pb.line_to((ox + *x2) * scale, (oy + *y2) * scale);
            if let Some(path) = pb.finish() {
                let stroke = Stroke { width: (*width * scale).max(0.5), ..Stroke::default() };
                pixmap.stroke_path(&path, &paint_from_rgba(*color), &stroke, Transform::identity(), None);
            }
        }
        DisplayItem::Polyline { points, width, color, closed, fill } => {
            if points.len() < 2 {
                return;
            }
            let mut pb = PathBuilder::new();
            pb.move_to((ox + points[0].0) * scale, (oy + points[0].1) * scale);
            for p in &points[1..] {
                pb.line_to((ox + p.0) * scale, (oy + p.1) * scale);
            }
            if *closed {
                pb.close();
            }
            if let Some(path) = pb.finish() {
                if let Some(fc) = fill {
                    pixmap.fill_path(&path, &paint_from_rgba(*fc), FillRule::Winding, Transform::identity(), None);
                }
                if *width > 0.0 {
                    let stroke = Stroke { width: (*width * scale).max(0.5), ..Stroke::default() };
                    pixmap.stroke_path(&path, &paint_from_rgba(*color), &stroke, Transform::identity(), None);
                }
            }
        }
        DisplayItem::ArcSector { cx, cy, radius, start_rad, sweep_rad, fill, stroke } => {
            let steps = (sweep_rad.abs() * 16.0).ceil().clamp(8.0, 56.0) as usize;
            let (scx, scy, sr) = ((ox + *cx) * scale, (oy + *cy) * scale, *radius * scale);
            let mut pb = PathBuilder::new();
            pb.move_to(scx, scy);
            for i in 0..=steps {
                let a = start_rad + sweep_rad * (i as f32 / steps as f32);
                pb.line_to(scx + sr * a.cos(), scy + sr * a.sin());
            }
            pb.close();
            if let Some(path) = pb.finish() {
                pixmap.fill_path(&path, &paint_from_rgba(*fill), FillRule::Winding, Transform::identity(), None);
                if let Some((sw, sc)) = stroke {
                    if *sw > 0.0 {
                        let st = Stroke { width: (*sw * scale).max(0.5), ..Stroke::default() };
                        pixmap.stroke_path(&path, &paint_from_rgba(*sc), &st, Transform::identity(), None);
                    }
                }
            }
        }
        DisplayItem::TextRun { x, y, height, text, role, size, color, underline, strike } => {
            draw_text_run(
                (ox + *x) * scale,
                (oy + *y) * scale,
                *size * scale,
                *height * scale,
                text,
                *role,
                *color,
                *underline,
                *strike,
                pixmap,
                font_system,
                mono_family,
                cache,
            );
        }
        DisplayItem::ImageBox { rect, .. } => {
            if let Some(path) = rounded_rect_path(
                (ox + rect.x) * scale,
                (oy + rect.y) * scale,
                rect.w * scale,
                rect.h * scale,
                4.0 * scale,
            ) {
                pixmap.stroke_path(
                    &path,
                    &paint_from_rgba(RgbaColor::rgb(0xd0, 0xd7, 0xde)),
                    &Stroke { width: scale, ..Stroke::default() },
                    Transform::identity(),
                    None,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_run(
    x_px: f32,
    y_px: f32,
    size_px: f32,
    height_px: f32,
    text: &str,
    role: FontRole,
    color: RgbaColor,
    underline: bool,
    strike: bool,
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    mono_family: &str,
    cache: &mut SwashCache,
) {
    if text.is_empty() {
        return;
    }
    // 坐标必须是有限值：`inf` 转整数会饱和成 `i32::MAX`，随后的加法溢出。
    if !x_px.is_finite() || !y_px.is_finite() {
        return;
    }
    let clean = text.replace('\n', " ");
    let sz = size_px.max(6.0);
    let lh = (sz * 1.35).round().max(sz + 2.0);
    let mut buf = Buffer::new(font_system, Metrics::new(sz, lh));
    let mut text_w: f32;
    {
        let mut bw = buf.borrow_with(font_system);
        bw.set_size(None, None);
        bw.set_text(&clean, &role_to_attrs(role, mono_family), Shaping::Advanced, None);
        bw.shape_until_scroll(false);
        text_w = bw.layout_runs().map(|r| r.line_w).fold(0.0_f32, f32::max);
        if !text_w.is_finite() {
            text_w = 0.0;
        }
    }

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let base_x = x_px.round() as i32;
    let base_y = y_px.round() as i32;
    let pixels = pixmap.pixels_mut();
    let ccolor = CosmicColor::rgba(color.r, color.g, color.b, color.a);

    buf.draw(font_system, cache, ccolor, |gx, gy, gw, gh, c| {
        let sa = c.a() as u32;
        if sa == 0 {
            return;
        }
        let inv = 255 - sa;
        let sr = (c.r() as u32 * sa + 127) / 255;
        let sg = (c.g() as u32 * sa + 127) / 255;
        let sb = (c.b() as u32 * sa + 127) / 255;
        for dy in 0..(gh as i32) {
            let py = base_y + gy + dy;
            if py < 0 || py >= ph {
                continue;
            }
            for dx in 0..(gw as i32) {
                let px = base_x + gx + dx;
                if px < 0 || px >= pw {
                    continue;
                }
                let idx = (py as usize) * (pw as usize) + (px as usize);
                let dst = pixels[idx];
                let na = ((sa + (dst.alpha() as u32 * inv + 127) / 255).min(255)) as u8;
                let nr = ((sr + (dst.red() as u32 * inv + 127) / 255).min(na as u32)) as u8;
                let ng = ((sg + (dst.green() as u32 * inv + 127) / 255).min(na as u32)) as u8;
                let nb = ((sb + (dst.blue() as u32 * inv + 127) / 255).min(na as u32)) as u8;
                if let Some(p) = PremultipliedColorU8::from_rgba(nr, ng, nb, na) {
                    pixels[idx] = p;
                }
            }
        }
    });

    if underline && text_w > 0.5 {
        if let Some(path) = rounded_rect_path(x_px, y_px + sz * 1.15, text_w, 1.5, 0.0) {
            pixmap.fill_path(&path, &paint_from_rgba(color), FillRule::Winding, Transform::identity(), None);
        }
    }
    if strike && text_w > 0.5 {
        if let Some(path) = rounded_rect_path(x_px, y_px + height_px * 0.5, text_w, 1.5, 0.0) {
            pixmap.fill_path(&path, &paint_from_rgba(color), FillRule::Winding, Transform::identity(), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use markdown::ast::parse_document;
    use mp_typeset::{LayoutCache, TypesetLabels, TypesetOptions, layout_document};
    use mt_core::config::TextWidth;
    use mt_core::theme::{ThemeId, builtin_theme};
    use std::collections::HashSet;

    /// 回归：中文出现在等宽文本（行内代码、代码块）里时，PNG 导出曾把其后的
    /// 文字全部推到无穷远。原因是 cosmic-text 的泛型等宽族遇到中文回退字形时
    /// 步进为 `inf`——debug 构建落盘整数溢出 panic，release 构建静默画坏。
    #[test]
    fn cjk_in_monospace_text_keeps_coordinates_finite() {
        let md = "中文 `代码` 结束\n\n```rust\n// 中文注释\nlet x = 1;\n```\n";
        let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
        let mut measurer = CosmicMeasurer::new();
        // 等宽度量必须是有限值，且两个汉字的宽度大于一个。
        let two = measurer.measure_width("代码", FontRole::Mono, 16.0);
        let one = measurer.measure_width("码", FontRole::Mono, 16.0);
        assert!(two.is_finite() && two > one && one > 0.0, "等宽度量应有限: {one} / {two}");

        let doc = parse_document(md, false);
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let opts = TypesetOptions {
            viewport_width: 920.0,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 1,
            live_override: None,
            folded_headings: &folded,
            labels: TypesetLabels::default(),
            gutter_width: 0.0,
            line_soft_breaks: false,
            visible_y: 0.0..f32::MAX,
        };
        let laid = layout_document(&doc, &opts, &mut cache, &mut measurer);
        let mut seen_tail = false;
        for block in &laid.blocks {
            for item in &block.items {
                if let DisplayItem::TextRun { x, y, text, .. } = item {
                    assert!(x.is_finite() && y.is_finite(), "文本坐标应有限: {text:?} @ ({x}, {y})");
                    seen_tail |= text.ends_with("结束");
                }
            }
        }
        assert!(seen_tail, "行内代码之后的文字不应丢失");
    }

    #[test]
    fn cjk_markdown_exports_a_decodable_png() {
        let md = "# 导出测试\n\n中文段落，包含 **加粗** 与 `代码`。\n\n```rust\nfn main() { /* 中文 */ }\n```\n";
        let bytes = crate::render::render_markdown_to_png_bytes(md, Some(ThemeId::Light))
            .expect("含中文等宽文本的 PNG 导出");
        let decoded = image::load_from_memory(&bytes).expect("解码 PNG");
        assert!(decoded.width() >= 900 && decoded.height() >= 200);
    }
}
