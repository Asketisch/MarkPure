//! WYSIWYG 排版画布渲染器：GPUI `TextMeasurer`、`LaidDocument` 虚拟化绘制、波浪拼写线、视觉滚动条及多光标/Vim 光标绘制。

use crate::theme_bridge::rgba_to_hsla;
use gpui_kit::{
    App, Bounds, Corners, Edges, Font, FontStyle, FontWeight, PathBuilder, Pixels, Point,
    SharedString, TextAlign, TextRun, Window, fill, font, point, px, quad,
};
use mp_editor::{TabSession, secondary_cursor_count};
use mp_typeset::{
    DisplayItem, FontRole, HitKind, LaidDocument, LayoutRect, TextMeasurer, shed_offscreen,
};
use mt_core::theme::{ResolvedTheme, RgbaColor};
use spellcheck::SpellError;

#[inline]
pub fn pf(p: Pixels) -> f32 {
    f32::from(p)
}

pub fn role_to_font(role: FontRole, ui_family: &str, mono_family: &str) -> Font {
    let mut f = match role {
        FontRole::Mono => font(SharedString::from(mono_family.to_string())),
        _ => font(SharedString::from(ui_family.to_string())),
    };
    match role {
        FontRole::ProseBold => f.weight = FontWeight::BOLD,
        FontRole::ProseItalic | FontRole::Math => f.style = FontStyle::Italic,
        FontRole::ProseBoldItalic => {
            f.weight = FontWeight::BOLD;
            f.style = FontStyle::Italic;
        }
        FontRole::Prose | FontRole::Mono => {}
    }
    f
}

/// 基于 GPUI `Window::text_system` 的精确文字宽度度量和行高回调。
pub struct GpuiMeasurer<'a> {
    pub window: &'a Window,
    pub ui_family: String,
    pub mono_family: String,
}

impl<'a> TextMeasurer for GpuiMeasurer<'a> {
    fn measure_width(&mut self, text: &str, role: FontRole, size: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let clean = if text.contains('\n') {
            text.replace('\n', " ")
        } else {
            text.to_string()
        };
        let f = role_to_font(role, &self.ui_family, &self.mono_family);
        let run = TextRun {
            len: clean.len(),
            font: f,
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = self
            .window
            .text_system()
            .shape_line(SharedString::from(clean), px(size), &[run], None);
        shaped.width().into()
    }

    fn line_height(&mut self, role: FontRole, size: f32) -> f32 {
        let factor = match role {
            FontRole::Mono => 1.48,
            _ => 1.62,
        };
        (size * factor).round().max(size + 6.0)
    }
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub screen_rect: LayoutRect,
    pub kind: HitKind,
}

#[derive(Debug, Clone)]
pub struct ImageOverlay {
    pub screen_rect: LayoutRect,
    pub url: String,
    pub alt: String,
}

#[derive(Debug, Clone)]
pub struct CanvasPaintOutput {
    pub hits: Vec<HitTarget>,
    pub images: Vec<ImageOverlay>,
    pub caret_screen_rect: Option<LayoutRect>,
}

/// 独立绘制一组 `DisplayItem`（供 Mermaid 缩放预览等独立画布复用）。
pub fn paint_display_items_standalone(
    items: &[DisplayItem],
    ox: f32,
    oy: f32,
    ui_family: &str,
    mono_family: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let mut dummy_imgs = Vec::new();
    for item in items {
        paint_display_item(item, ox, oy, 1.0, ui_family, mono_family, &mut dummy_imgs, window, cx);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_wysiwyg_document(
    bounds: Bounds<Pixels>,
    scroll_y: f32,
    laid: &mut LaidDocument,
    tab: &TabSession,
    theme: &ResolvedTheme,
    ui_family: &str,
    mono_family: &str,
    focus_mode: bool,
    vim_enabled: bool,
    spell_errors: &[SpellError],
    hovered_block: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> CanvasPaintOutput {
    let view_h = pf(bounds.size.height);
    let visible = laid.visible_range(scroll_y - 120.0, scroll_y + view_h + 120.0);
    shed_offscreen(laid, visible.clone());

    let origin_x = pf(bounds.origin.x) + laid.content_left;
    let origin_y = pf(bounds.origin.y) - scroll_y;
    let mut hits = Vec::new();
    let mut images = Vec::new();

    let active_caret_byte = tab
        .selection
        .primary_position()
        .map(|c| tab.document.char_to_byte(c))
        .unwrap_or(0);

    // 1. 分块绘制可见区内的 DisplayItem
    for bi in visible {
        let block = &laid.blocks[bi];
        if block.shed {
            continue;
        }
        let by = origin_y + laid.tops[bi];
        let is_active_block =
            active_caret_byte >= block.source_range.start && active_caret_byte <= block.source_range.end;

        // 仅在鼠标悬停块时在最左侧安全区绘制精致 6 点把手（绝不遮挡标题折叠箭头）
        if hovered_block == Some(bi) && laid.content_left >= 40.0 {
            let grip_col = rgba_to_hsla(theme.text_secondary.with_alpha(0.35));
            for r in 0..3 {
                for c in 0..2 {
                    let dot = LayoutRect::new(
                        origin_x - 35.0 + (c as f32) * 4.5,
                        by + 8.0 + (r as f32) * 4.5,
                        2.5,
                        2.5,
                    );
                    window.paint_quad(fill(to_bounds(dot), grip_col));
                }
            }
        }

        let dim_alpha = if focus_mode && !is_active_block { 0.36 } else { 1.0 };

        for item in &block.items {
            paint_display_item(
                item,
                origin_x,
                by,
                dim_alpha,
                ui_family,
                mono_family,
                &mut images,
                window,
                cx,
            );
        }

        for h in &block.hits {
            hits.push(HitTarget {
                screen_rect: h.rect.translate(origin_x, by),
                kind: h.kind.clone(),
            });
        }
    }

    // 2. 绘制拼写检查红波浪线
    paint_spellcheck_squiggles(laid, spell_errors, origin_x, origin_y, window);

    // 3. 绘制精确单行/多行选区高亮与多光标/Vim 光标
    let mut caret_screen_rect = None;
    for (idx, sel) in tab.selection.ranges.iter().enumerate() {
        let from_b = tab.document.char_to_byte(sel.from());
        let to_b = tab.document.char_to_byte(sel.to());
        let head_b = tab.document.char_to_byte(sel.head);

        if !sel.is_empty()
            && let (Some((x1, y1, h1)), Some((x2, y2, h2))) =
                (laid.byte_to_point(from_b), laid.byte_to_point(to_b))
        {
            let sel_col = rgba_to_hsla(theme.accent.with_alpha(0.24));
            let bx = pf(bounds.origin.x);
            let by_base = pf(bounds.origin.y) - scroll_y;
            if (y1 - y2).abs() < 4.0 {
                let r = LayoutRect::new(bx + x1.min(x2), by_base + y1, (x2 - x1).abs().max(4.0), h1);
                window.paint_quad(fill(to_bounds(r), sel_col));
            } else {
                let col_l = bx + laid.content_left;
                let col_r = col_l + laid.content_width;
                let first_x = bx + x1;
                let first_w = (col_r - first_x).max(4.0);
                window.paint_quad(fill(to_bounds(LayoutRect::new(first_x, by_base + y1, first_w, h1)), sel_col));
                let mid_top = by_base + y1 + h1;
                let mid_h = (by_base + y2 - mid_top).max(0.0);
                if mid_h > 1.0 {
                    window.paint_quad(fill(to_bounds(LayoutRect::new(col_l, mid_top, laid.content_width, mid_h)), sel_col));
                }
                let last_w = (bx + x2 - col_l).max(4.0);
                window.paint_quad(fill(to_bounds(LayoutRect::new(col_l, by_base + y2, last_w, h2)), sel_col));
            }
        }

        if let Some((cx_doc, cy_doc, ch)) = laid.byte_to_point(head_b) {
            let sx = pf(bounds.origin.x) + cx_doc;
            let sy = pf(bounds.origin.y) - scroll_y + cy_doc;
            let is_primary = idx == tab.selection.primary_index;
            let shape = if vim_enabled {
                tab.vim.mode.caret_shape(is_primary)
            } else {
                mp_vim::CaretShape::Bar
            };
            let caret_rect = match shape {
                mp_vim::CaretShape::Block => LayoutRect::new(sx, sy + 2.0, 9.0, ch - 4.0),
                mp_vim::CaretShape::Underline => LayoutRect::new(sx, sy + ch - 4.0, 10.0, 2.5),
                mp_vim::CaretShape::Hollow => LayoutRect::new(sx, sy + 2.0, 9.0, ch - 4.0),
                mp_vim::CaretShape::Bar => LayoutRect::new(sx, sy + 2.0, 2.0, ch - 4.0),
            };
            if shape == mp_vim::CaretShape::Hollow {
                window.paint_quad(quad(
                    to_bounds(caret_rect),
                    Corners::all(px(1.0)),
                    gpui_kit::transparent_black(),
                    Edges::all(px(1.5)),
                    rgba_to_hsla(theme.accent),
                    gpui_kit::BorderStyle::Solid,
                ));
            } else {
                let col = if shape == mp_vim::CaretShape::Block {
                    theme.accent.with_alpha(0.45)
                } else if is_primary {
                    theme.accent
                } else {
                    theme.accent.with_alpha(0.75)
                };
                window.paint_quad(fill(to_bounds(caret_rect), rgba_to_hsla(col)));
            }
            if is_primary {
                caret_screen_rect = Some(caret_rect);
            }
        }
    }

    // 4. 绘制右侧极简视觉滚动条滑块
    if laid.total_height > view_h + 4.0 && view_h > 40.0 {
        let ratio = (view_h / laid.total_height).clamp(0.06, 1.0);
        let thumb_h = (view_h * ratio).max(32.0);
        let max_scroll = (laid.total_height - view_h).max(1.0);
        let progress = (scroll_y / max_scroll).clamp(0.0, 1.0);
        let thumb_y = pf(bounds.origin.y) + 4.0 + progress * (view_h - thumb_h - 8.0);
        let thumb_x = pf(bounds.origin.x) + pf(bounds.size.width) - 9.0;
        let thumb_rect = LayoutRect::new(thumb_x, thumb_y, 5.5, thumb_h);
        window.paint_quad(quad(
            to_bounds(thumb_rect),
            Corners::all(px(3.0)),
            rgba_to_hsla(theme.scrollbar_thumb.with_alpha(0.55)),
            Edges::default(),
            gpui_kit::transparent_black(),
            gpui_kit::BorderStyle::Solid,
        ));
    }

    let _ = secondary_cursor_count(tab);
    CanvasPaintOutput {
        hits,
        images,
        caret_screen_rect,
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_display_item(
    item: &DisplayItem,
    ox: f32,
    oy: f32,
    alpha: f32,
    ui_family: &str,
    mono_family: &str,
    images: &mut Vec<ImageOverlay>,
    window: &mut Window,
    cx: &mut App,
) {
    match item {
        DisplayItem::FillRect { rect, radius, color } => {
            let r = rect.translate(ox, oy);
            let mut c = *color;
            c.a = ((c.a as f32) * alpha) as u8;
            window.paint_quad(quad(
                to_bounds(r),
                Corners::all(px(*radius)),
                rgba_to_hsla(c),
                Edges::default(),
                gpui_kit::transparent_black(),
                gpui_kit::BorderStyle::Solid,
            ));
        }
        DisplayItem::StrokeRect { rect, radius, width, color } => {
            let r = rect.translate(ox, oy);
            let mut c = *color;
            c.a = ((c.a as f32) * alpha) as u8;
            window.paint_quad(quad(
                to_bounds(r),
                Corners::all(px(*radius)),
                gpui_kit::transparent_black(),
                Edges::all(px(*width)),
                rgba_to_hsla(c),
                gpui_kit::BorderStyle::Solid,
            ));
        }
        DisplayItem::Line { x1, y1, x2, y2, width, color } => {
            let mut c = *color;
            c.a = ((c.a as f32) * alpha) as u8;
            let mut pb = PathBuilder::stroke(px(*width));
            pb.move_to(point(px(ox + *x1), px(oy + *y1)));
            pb.line_to(point(px(ox + *x2), px(oy + *y2)));
            if let Ok(path) = pb.build() {
                window.paint_path(path, rgba_to_hsla(c));
            }
        }
        DisplayItem::Polyline { points, width, color, closed, fill: fill_col } => {
            if points.len() < 2 {
                return;
            }
            if *closed && let Some(fc) = fill_col {
                let mut c = *fc;
                c.a = ((c.a as f32) * alpha) as u8;
                let mut pb = PathBuilder::fill();
                pb.move_to(point(px(ox + points[0].0), px(oy + points[0].1)));
                for p in &points[1..] {
                    pb.line_to(point(px(ox + p.0), px(oy + p.1)));
                }
                pb.close();
                if let Ok(path) = pb.build() {
                    window.paint_path(path, rgba_to_hsla(c));
                }
            }
            if *width > 0.0 {
                let mut c = *color;
                c.a = ((c.a as f32) * alpha) as u8;
                let mut pb = PathBuilder::stroke(px(*width));
                pb.move_to(point(px(ox + points[0].0), px(oy + points[0].1)));
                for p in &points[1..] {
                    pb.line_to(point(px(ox + p.0), px(oy + p.1)));
                }
                if *closed {
                    pb.close();
                }
                if let Ok(path) = pb.build() {
                    window.paint_path(path, rgba_to_hsla(c));
                }
            }
        }
        DisplayItem::ArcSector { cx: acx, cy: acy, radius, start_rad, sweep_rad, fill: fc, stroke } => {
            let steps = (sweep_rad.abs() * 14.0).ceil().clamp(6.0, 48.0) as usize;
            let full_circle = sweep_rad.abs() >= std::f32::consts::TAU - 0.01;
            let mut pb = PathBuilder::fill();
            if !full_circle {
                pb.move_to(point(px(ox + *acx), px(oy + *acy)));
            }
            for i in 0..=steps {
                let a = start_rad + sweep_rad * (i as f32 / steps as f32);
                let pt = point(px(ox + acx + radius * a.cos()), px(oy + acy + radius * a.sin()));
                if i == 0 && full_circle { pb.move_to(pt); } else { pb.line_to(pt); }
            }
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, rgba_to_hsla(*fc));
            }
            if let Some((sw, sc)) = stroke {
                let mut spb = PathBuilder::stroke(px(*sw));
                for i in 0..=steps {
                    let a = start_rad + sweep_rad * (i as f32 / steps as f32);
                    let pt = point(px(ox + acx + radius * a.cos()), px(oy + acy + radius * a.sin()));
                    if i == 0 { spb.move_to(pt); } else { spb.line_to(pt); }
                }
                spb.close();
                if let Ok(path) = spb.build() {
                    window.paint_path(path, rgba_to_hsla(*sc));
                }
            }
        }
        DisplayItem::TextRun { x, y, height, text, role, size, color, underline, strike } => {
            if text.is_empty() {
                return;
            }
            let mut c = *color;
            c.a = ((c.a as f32) * alpha) as u8;
            let hsla = rgba_to_hsla(c);
            let clean = if text.contains('\n') { text.replace('\n', " ") } else { text.clone() };
            let f = role_to_font(*role, ui_family, mono_family);
            let run = TextRun {
                len: clean.len(),
                font: f,
                color: hsla,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(SharedString::from(clean), px(*size), &[run], None);
            let w = pf(shaped.width());
            let _ = shaped.paint(
                point(px(ox + *x), px(oy + *y)),
                px(*height),
                TextAlign::Left,
                None,
                window,
                cx,
            );
            if *underline {
                window.paint_quad(fill(
                    Bounds::new(point(px(ox + *x), px(oy + *y + *size * 1.22)), gpui_kit::size(px(w), px(1.2))),
                    hsla,
                ));
            }
            if *strike {
                window.paint_quad(fill(
                    Bounds::new(point(px(ox + *x), px(oy + *y + *height * 0.5)), gpui_kit::size(px(w), px(1.2))),
                    hsla,
                ));
            }
        }
        DisplayItem::ImageBox { rect, url, alt } => {
            images.push(ImageOverlay {
                screen_rect: rect.translate(ox, oy),
                url: url.clone(),
                alt: alt.clone(),
            });
        }
    }
}

fn paint_spellcheck_squiggles(
    laid: &LaidDocument,
    errors: &[SpellError],
    ox: f32,
    oy: f32,
    window: &mut Window,
) {
    let err_col = rgba_to_hsla(RgbaColor::rgb(0xd3, 0x2f, 0x2f));
    for err in errors.iter().take(120) {
        if let (Some((x1, y1, h)), Some((x2, _, _))) = (laid.byte_to_point(err.start), laid.byte_to_point(err.end)) {
            let w = (x2 - x1).max(12.0);
            let sy = oy + y1 + h * 0.86;
            let sx = ox - laid.content_left + x1;
            let mut pb = PathBuilder::stroke(px(1.2));
            let step = 3.5f32;
            let mut x = 0.0f32;
            let mut up = false;
            pb.move_to(point(px(sx), px(sy)));
            while x < w {
                x = (x + step).min(w);
                let dy = if up { -1.6 } else { 1.6 };
                pb.line_to(point(px(sx + x), px(sy + dy)));
                up = !up;
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, err_col);
            }
        }
    }
}

pub fn to_bounds(r: LayoutRect) -> Bounds<Pixels> {
    Bounds::new(point(px(r.x), px(r.y)), gpui_kit::size(px(r.w), px(r.h)))
}

pub fn screen_pt_to_doc(pt: Point<Pixels>, canvas_bounds: Bounds<Pixels>, scroll_y: f32) -> (f32, f32) {
    (pf(pt.x) - pf(canvas_bounds.origin.x), pf(pt.y) - pf(canvas_bounds.origin.y) + scroll_y)
}
