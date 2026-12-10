//! 基于 `syntect` 的代码块词法高亮与围栏排版。

use crate::items::*;
use mt_core::theme::{ResolvedTheme, RgbaColor};
use std::ops::Range;
use std::sync::OnceLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
static THEME_SET: OnceLock<ThemeSet> = OnceLock::new();

fn syntax_set() -> &'static SyntaxSet {
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
    THEME_SET.get_or_init(ThemeSet::load_defaults)
}

/// 将单段源码切分为带颜色的 `TextRun`（也供独立源码编辑视图复用）。
pub fn highlight_code_lines(
    lang: Option<&str>,
    code: &str,
    is_dark: bool,
    fallback_fg: RgbaColor,
) -> Vec<Vec<(String, RgbaColor)>> {
    let ss = syntax_set();
    let ts = theme_set();
    let theme_name = if is_dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    };
    let syn_theme = ts
        .themes
        .get(theme_name)
        .or_else(|| ts.themes.values().next());
    let syntax = lang
        .and_then(|l| ss.find_syntax_by_token(l))
        .unwrap_or_else(|| ss.find_syntax_plain_text());

    let mut out = Vec::new();
    let Some(syn_theme) = syn_theme else {
        for line in code.split('\n') {
            out.push(vec![(line.to_string(), fallback_fg)]);
        }
        return out;
    };

    let mut h = HighlightLines::new(syntax, syn_theme);
    for line in syntect::util::LinesWithEndings::from(code) {
        let stripped = line.trim_end_matches(['\r', '\n']);
        match h.highlight_line(line, ss) {
            Ok(ranges) => {
                let mut runs = Vec::new();
                let mut consumed = 0usize;
                for (style, text) in ranges {
                    let remain = stripped.len().saturating_sub(consumed);
                    if remain == 0 {
                        break;
                    }
                    let slice = &text[..text.len().min(remain)];
                    if !slice.is_empty() {
                        runs.push((
                            slice.to_string(),
                            RgbaColor::new(
                                style.foreground.r,
                                style.foreground.g,
                                style.foreground.b,
                                style.foreground.a,
                            ),
                        ));
                        consumed += slice.len();
                    }
                }
                out.push(runs);
            }
            Err(_) => out.push(vec![(stripped.to_string(), fallback_fg)]),
        }
    }
    if out.is_empty() {
        out.push(Vec::new());
    }
    out
}

/// 排版整个围栏代码块，生成背景框、顶栏、语言标签、复制按钮与行锚点。
#[allow(clippy::too_many_arguments)]
pub fn layout_code_block(
    lang: Option<&str>,
    code: &str,
    fence_range: &Range<usize>,
    width: f32,
    base_size: f32,
    copy_label: &str,
    theme: &ResolvedTheme,
    measurer: &mut dyn TextMeasurer,
) -> LaidBlock {
    let code_size = (base_size * 0.875).max(11.0);
    let line_h = measurer.line_height(FontRole::Mono, code_size);
    let pad_x = 14.0;
    let pad_y = 11.0;
    let header_h = 28.0;
    let highlighted = highlight_code_lines(lang, code, theme.is_dark, theme.text);
    let total_h = header_h + pad_y * 2.0 + (highlighted.len() as f32) * line_h;

    let mut items = Vec::new();
    let rect = LayoutRect::new(0.0, 2.0, width, total_h);
    items.push(DisplayItem::FillRect {
        rect,
        radius: 6.0,
        color: theme.code_block_bg,
    });
    items.push(DisplayItem::FillRect {
        rect: LayoutRect::new(0.0, 2.0, width, header_h),
        radius: 6.0,
        color: theme.bg_secondary.with_alpha(0.65),
    });
    items.push(DisplayItem::Line {
        x1: 0.0,
        y1: 2.0 + header_h,
        x2: width,
        y2: 2.0 + header_h,
        width: 1.0,
        color: theme.border,
    });
    items.push(DisplayItem::StrokeRect {
        rect,
        radius: 6.0,
        width: 1.0,
        color: theme.border,
    });

    let lang_text = lang.unwrap_or("text");
    items.push(DisplayItem::TextRun {
        x: pad_x,
        y: 8.0,
        height: 18.0,
        text: lang_text.to_string(),
        role: FontRole::Mono,
        size: (code_size * 0.82).max(10.5),
        color: theme.text_secondary,
        underline: false,
        strike: false,
    });

    let copy_w = (measurer.measure_width(copy_label, FontRole::Prose, 11.0) + 16.0).max(46.0);
    let copy_rect = LayoutRect::new(width - copy_w - 8.0, 6.0, copy_w, 20.0);
    items.push(DisplayItem::FillRect {
        rect: copy_rect,
        radius: 4.0,
        color: theme.bg.with_alpha(0.55),
    });
    items.push(DisplayItem::StrokeRect {
        rect: copy_rect,
        radius: 4.0,
        width: 1.0,
        color: theme.border,
    });
    items.push(DisplayItem::TextRun {
        x: copy_rect.x + 8.0,
        y: 8.0,
        height: 16.0,
        text: copy_label.to_string(),
        role: FontRole::Prose,
        size: 11.0,
        color: theme.text_secondary,
        underline: false,
        strike: false,
    });

    let mut anchors = Vec::new();
    let mut y = 2.0 + header_h + pad_y;
    let mut byte_cursor = fence_range.start;
    for line_runs in highlighted {
        let mut x = pad_x;
        anchors.push(CaretAnchor {
            source_byte: byte_cursor.min(fence_range.end),
            x,
            y,
            h: line_h,
        });
        for (seg, color) in line_runs {
            let w = measurer.measure_width(&seg, FontRole::Mono, code_size);
            items.push(DisplayItem::TextRun {
                x,
                y,
                height: line_h,
                text: seg.clone(),
                role: FontRole::Mono,
                size: code_size,
                color,
                underline: false,
                strike: false,
            });
            byte_cursor += seg.len();
            x += w;
        }
        byte_cursor += 1;
        y += line_h;
    }

    LaidBlock {
        height: total_h + 12.0,
        items,
        hits: vec![HitRegion {
            rect: copy_rect,
            kind: HitKind::CodeCopy(code.to_string()),
        }],
        anchors,
        scroller: None,
        source_range: fence_range.clone(),
        start_line: 0,
        block_hash: 0,
        shed: false,
    }
}
