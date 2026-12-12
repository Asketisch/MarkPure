//! 行内富文本断行排版（含连续文本合并塑形、行内公式、行内代码/标签胶囊与点击热区）。

pub(crate) use crate::inline_words::translate_item;
use crate::inline_words::{font_for_style, measure_word_width, split_into_words, token_size};
use crate::items::*;
use crate::math::typeset_math;
use markdown::ast::{InlineContent, InlineExtra};
use mt_core::theme::{ResolvedTheme, RgbaColor};

#[derive(Clone, Copy, PartialEq)]
struct RunKey {
    y_draw: f32,
    role: FontRole,
    size: f32,
    color: RgbaColor,
    underline: bool,
    strike: bool,
}

struct PendingRun {
    x: f32,
    end_x: f32,
    line_h: f32,
    key: RunKey,
    text: String,
}

#[derive(Clone, Copy, PartialEq)]
enum PillKind {
    Code,
    Highlight,
    Tag,
}

struct PendingPill {
    kind: PillKind,
    x: f32,
    end_x: f32,
    y: f32,
    line_h: f32,
}

fn flush_run(pending: &mut Option<PendingRun>, items: &mut Vec<DisplayItem>) {
    if let Some(r) = pending.take() {
        items.push(DisplayItem::TextRun {
            x: r.x,
            y: r.key.y_draw,
            height: r.line_h,
            text: r.text,
            role: r.key.role,
            size: r.key.size,
            color: r.key.color,
            underline: r.key.underline,
            strike: r.key.strike,
        });
    }
}

fn flush_pill(pending: &mut Option<PendingPill>, bg_items: &mut Vec<DisplayItem>, theme: &ResolvedTheme) {
    if let Some(p) = pending.take() {
        let (pad_x, radius, color) = match p.kind {
            PillKind::Code => (3.0, 4.0, theme.code_bg),
            PillKind::Highlight => (1.0, 2.0, theme.highlight_bg),
            PillKind::Tag => (3.5, 4.0, theme.accent.with_alpha(0.16)),
        };
        bg_items.push(DisplayItem::FillRect {
            rect: LayoutRect::new(
                p.x - pad_x,
                p.y + 2.0,
                (p.end_x - p.x) + pad_x * 2.0,
                (p.line_h - 4.0).max(12.0),
            ),
            radius,
            color,
        });
    }
}

/// 将 `InlineContent` 排成带精确坐标与锚点的 `DisplayItem` / `HitRegion` / `CaretAnchor`。
///
/// `line_soft_breaks`：段内软换行各占一行（编辑视图）；`false` 时按 CommonMark
/// 折成空格（预览与导出）。
#[allow(clippy::too_many_arguments)]
pub fn layout_inline(
    content: &InlineContent,
    origin_x: f32,
    origin_y: f32,
    max_width: f32,
    base_size: f32,
    base_color: RgbaColor,
    line_soft_breaks: bool,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> (f32, Vec<DisplayItem>, Vec<HitRegion>, Vec<CaretAnchor>) {
    layout_inline_with_bold(
        content, origin_x, origin_y, max_width, base_size, base_color, false, line_soft_breaks, theme, measurer,
    )
}

/// 支持默认加粗（标题与表头）的行内排版入口，合并同行同样式连续文本以保留字距与连字。
#[allow(clippy::too_many_arguments)]
pub fn layout_inline_with_bold(
    content: &InlineContent,
    origin_x: f32,
    origin_y: f32,
    max_width: f32,
    base_size: f32,
    base_color: RgbaColor,
    default_bold: bool,
    line_soft_breaks: bool,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> (f32, Vec<DisplayItem>, Vec<HitRegion>, Vec<CaretAnchor>) {
    let base_role = if default_bold { FontRole::ProseBold } else { FontRole::Prose };
    let line_h = measurer.line_height(base_role, base_size);
    let mut bg_items = Vec::new();
    let mut fg_items = Vec::new();
    let mut hits = Vec::new();
    let mut anchors = Vec::new();

    if content.text.is_empty() {
        anchors.push(CaretAnchor { source_byte: content.source_base, x: origin_x, y: origin_y, h: line_h });
        return (line_h, fg_items, hits, anchors);
    }

    let mut words = split_into_words(content);
    if !line_soft_breaks {
        // 预览 / 导出：软换行按 CommonMark 折成空格。解析层在 ↵ 记号后已发射
        // 一个空格，这里只摘掉记号本身。
        words.retain(|w| !w.iter().all(|t| t.style.soft_break));
    }
    let mut x = origin_x;
    let mut y = origin_y;
    let max_right = origin_x + max_width.max(40.0);
    let mut img_idx = 0usize;
    let mut pending_run: Option<PendingRun> = None;
    let mut pending_pill: Option<PendingPill> = None;

    let mut wi = 0usize;
    while let Some(word) = words.get(wi) {
        wi += 1;
        if word.len() == 1 && word[0].text == "\n" {
            flush_run(&mut pending_run, &mut fg_items);
            flush_pill(&mut pending_pill, &mut bg_items, theme);
            let sb = content.source_base + content.map.source_of(word[0].byte_start).unwrap_or(0);
            anchors.push(CaretAnchor { source_byte: sb, x, y, h: line_h });
            x = origin_x;
            y += line_h;
            continue;
        }

        // 软换行记号（soft_breaks=false 的解析产物）：另起一行，行尾留一个弱化的
        // ↵，表示「这是软换行，严格 CommonMark 下导出为空格」。独立绘制不与相邻
        // 文本合并塑形；光标可落在其源位置。
        if word.iter().all(|t| t.style.soft_break) {
            flush_run(&mut pending_run, &mut fg_items);
            flush_pill(&mut pending_pill, &mut bg_items, theme);
            let tok = &word[0];
            let sb = content.source_base + content.map.source_of(tok.byte_start).unwrap_or(0);
            let glyph_size = base_size * 0.8;
            fg_items.push(DisplayItem::TextRun {
                x,
                y: y + base_size * 0.18,
                height: line_h,
                text: tok.text.clone(),
                role: FontRole::Prose,
                size: glyph_size,
                color: base_color.with_alpha(0.45),
                underline: false,
                strike: false,
            });
            anchors.push(CaretAnchor { source_byte: sb, x, y, h: line_h });
            // 记号后由解析层发射的空格只服务于折成一行；逐行显示时摘掉，免得落到行首。
            if words.get(wi).is_some_and(|n| n.len() == 1 && n[0].text == " ") {
                wi += 1;
            }
            x = origin_x;
            y += line_h;
            continue;
        }

        if word.iter().all(|t| t.style.math) && !word[0].style.marker {
            flush_run(&mut pending_run, &mut fg_items);
            flush_pill(&mut pending_pill, &mut bg_items, theme);
            let tex: String = word.iter().map(|t| t.text.as_str()).collect();
            let mb = typeset_math(&tex, base_size, false, base_color, measurer);
            if x > origin_x && x + mb.width > max_right {
                x = origin_x;
                y += line_h;
            }
            let baseline = y + line_h * 0.72;
            for mut item in mb.items {
                translate_item(&mut item, x, baseline);
                fg_items.push(item);
            }
            let sb = content.source_base + content.map.source_of(word[0].byte_start).unwrap_or(0);
            anchors.push(CaretAnchor { source_byte: sb, x, y, h: line_h });
            x += mb.width + 2.0;
            continue;
        }

        let word_w = measure_word_width(word, base_size, default_bold, measurer);
        if x > origin_x && x + word_w > max_right && !word.iter().all(|t| t.text == " ") {
            flush_run(&mut pending_run, &mut fg_items);
            flush_pill(&mut pending_pill, &mut bg_items, theme);
            x = origin_x;
            y += line_h;
        }

        for tok in word {
            let sb = content.source_base + content.map.source_of(tok.byte_start).unwrap_or(0);
            if tok.text == "\u{FFFC}" {
                flush_run(&mut pending_run, &mut fg_items);
                flush_pill(&mut pending_pill, &mut bg_items, theme);
                if let Some(img) = content.images.get(img_idx) {
                    img_idx += 1;
                    let w = img.width.unwrap_or(max_width.min(380.0)).min(max_width);
                    let h = (w * 0.6).max(60.0);
                    if x > origin_x {
                        x = origin_x;
                        y += line_h;
                    }
                    let img_x = match img.align {
                        markdown::ast::ImageAlign::Center => origin_x + ((max_width - w) * 0.5).max(0.0),
                        markdown::ast::ImageAlign::Right => origin_x + (max_width - w).max(0.0),
                        _ => x,
                    };
                    let rect = LayoutRect::new(img_x, y + 4.0, w, h);
                    fg_items.push(DisplayItem::ImageBox { rect, url: img.url.clone(), alt: img.alt.clone() });
                    hits.push(HitRegion { rect, kind: HitKind::Image(img.source_range.clone()) });
                    anchors.push(CaretAnchor { source_byte: sb, x: img_x, y, h });
                    y += h + 8.0;
                    x = origin_x;
                }
                continue;
            }

            let role = font_for_style(tok.style, default_bold);
            let sz = token_size(tok.style, base_size);
            let mut y_draw = y;
            if tok.style.superscript {
                y_draw -= base_size * 0.25;
            } else if tok.style.subscript {
                y_draw += base_size * 0.2;
            }

            let color = if tok.style.marker {
                theme.text_secondary.with_alpha(0.62)
            } else {
                match &tok.extra {
                    InlineExtra::Link { .. } | InlineExtra::WikiLink { .. } | InlineExtra::FootnoteRef { .. } => theme.link_color,
                    InlineExtra::Tag { .. } => theme.accent,
                    InlineExtra::None => base_color,
                }
            };
            let underline = tok.style.preedit
                || (!tok.style.marker && matches!(tok.extra, InlineExtra::Link { .. } | InlineExtra::WikiLink { .. }));

            let pill_kind = if tok.style.code && !tok.style.marker {
                Some(PillKind::Code)
            } else if tok.style.highlight && !tok.style.marker {
                Some(PillKind::Highlight)
            } else if !tok.style.marker && matches!(tok.extra, InlineExtra::Tag { .. }) {
                Some(PillKind::Tag)
            } else {
                None
            };

            let run_key = RunKey { y_draw, role, size: sz, color, underline, strike: tok.style.strike };
            let entering_padded_pill = matches!(pill_kind, Some(PillKind::Code | PillKind::Tag))
                && pending_pill.as_ref().is_none_or(|p| p.kind != pill_kind.unwrap() || (p.y - y).abs() > 0.5);
            let exiting_padded_pill = pending_pill
                .as_ref()
                .is_some_and(|p| matches!(p.kind, PillKind::Code | PillKind::Tag))
                && pill_kind != pending_pill.as_ref().map(|p| p.kind);
            if exiting_padded_pill {
                flush_run(&mut pending_run, &mut fg_items);
                flush_pill(&mut pending_pill, &mut bg_items, theme);
                x += 3.5;
            }
            if entering_padded_pill && x > origin_x {
                flush_run(&mut pending_run, &mut fg_items);
                x += 3.5;
            }

            let token_start_x = x;
            let token_w = if let Some(ref mut pr) = pending_run {
                if pr.key == run_key && (pr.end_x - x).abs() < 0.5 {
                    let prev_w = pr.end_x - pr.x;
                    pr.text.push_str(&tok.text);
                    let new_w = measurer.measure_width(&pr.text, role, sz);
                    pr.end_x = pr.x + new_w;
                    (new_w - prev_w).max(0.0)
                } else {
                    flush_run(&mut pending_run, &mut fg_items);
                    let w = measurer.measure_width(&tok.text, role, sz);
                    pending_run = Some(PendingRun { x, end_x: x + w, line_h, key: run_key, text: tok.text.clone() });
                    w
                }
            } else {
                let w = measurer.measure_width(&tok.text, role, sz);
                pending_run = Some(PendingRun { x, end_x: x + w, line_h, key: run_key, text: tok.text.clone() });
                w
            };

            let next_x = pending_run.as_ref().map(|p| p.end_x).unwrap_or(x + token_w);
            match pill_kind {
                Some(pk) => {
                    if let Some(ref mut pp) = pending_pill && pp.kind == pk && (pp.y - y).abs() < 0.5 {
                        pp.end_x = next_x;
                    } else {
                        flush_pill(&mut pending_pill, &mut bg_items, theme);
                        pending_pill = Some(PendingPill { kind: pk, x: token_start_x, end_x: next_x, y, line_h });
                    }
                }
                None => flush_pill(&mut pending_pill, &mut bg_items, theme),
            }

            let hit_w = (next_x - token_start_x).max(token_w);
            match &tok.extra {
                InlineExtra::Link { url } => hits.push(HitRegion {
                    rect: LayoutRect::new(token_start_x, y, hit_w, line_h),
                    kind: HitKind::Link(url.clone()),
                }),
                InlineExtra::WikiLink { target } => hits.push(HitRegion {
                    rect: LayoutRect::new(token_start_x, y, hit_w, line_h),
                    kind: HitKind::WikiLink(target.clone()),
                }),
                InlineExtra::Tag { name } => hits.push(HitRegion {
                    rect: LayoutRect::new(token_start_x, y, hit_w, line_h),
                    kind: HitKind::Tag(name.clone()),
                }),
                InlineExtra::FootnoteRef { label, number } => hits.push(HitRegion {
                    rect: LayoutRect::new(token_start_x, y, hit_w, line_h),
                    kind: HitKind::FootnoteRef {
                        source_byte: sb,
                        label: label.clone(),
                        number: *number,
                    },
                }),
                _ => {}
            }

            anchors.push(CaretAnchor { source_byte: sb, x: token_start_x, y, h: line_h });
            x = next_x;
        }
    }

    flush_run(&mut pending_run, &mut fg_items);
    flush_pill(&mut pending_pill, &mut bg_items, theme);

    anchors.push(CaretAnchor {
        source_byte: content.source_base + content.map.source_of(content.text.len()).unwrap_or(0),
        x,
        y,
        h: line_h,
    });

    bg_items.extend(fg_items);
    let total_h = (y - origin_y) + line_h;
    (total_h, bg_items, hits, anchors)
}
