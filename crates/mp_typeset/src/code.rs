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

/// 排版整个围栏代码块，生成背景框、顶栏、语言标签、复制按钮与逐 token 光标锚点。
#[allow(clippy::too_many_arguments)]
pub fn layout_code_block(
    lang: Option<&str>,
    code: &str,
    fence_range: &Range<usize>,
    body_range: &Range<usize>,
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

    // 逐 token 光标锚点：字节自 body_range（代码体真实区间，不含围栏行）
    // 起算，与绘制的片段一一对应——点击/导航到某行某列时逻辑光标与可视
    // 位置一致。旧行锚点方案从围栏行起算且每行只有一个锚点，光标会错
    // 位一整行。
    let mut anchors = Vec::new();
    let mut y = 2.0 + header_h + pad_y;
    let mut byte_cursor = body_range.start;
    for line_runs in highlighted {
        let mut x = pad_x;
        anchors.push(CaretAnchor {
            source_byte: byte_cursor.min(body_range.end),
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
            // 片段中每个字符一个锚点：代码行内点击才能落到正确列。
            let seg_start = byte_cursor;
            for (ci, _ch) in seg.char_indices() {
                anchors.push(CaretAnchor {
                    source_byte: (seg_start + ci).min(body_range.end),
                    x: x + measurer.measure_width(&seg[..ci], FontRole::Mono, code_size),
                    y,
                    h: line_h,
                });
            }
            byte_cursor += seg.len();
            x += w;
        }
        byte_cursor += 1; // 换行符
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
        block_index: 0,
        shed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ApproxMeasurer;
    use markdown::ast::{MdBlock, parse_document};
    use mt_core::theme::{ThemeId, builtin_theme};

    /// 代码块锚点必须逐字符对应代码体：不含围栏行、与行列对齐。
    #[test]
    fn code_block_anchors_map_to_body_chars() {
        let md = "```rust\nfn main() {}\nlet x = 1;\n```\n\n段落\n";
        let doc = parse_document(md, false);
        let MdBlock::CodeBlock { lang, code, fence_range, body_range, .. } = &doc.blocks[0] else {
            panic!("code block");
        };
        assert_eq!(code, "fn main() {}\nlet x = 1;\n");
        // body_range 不含围栏行（旧行为是 fence_range == body_range）。
        assert_eq!(&md[body_range.clone()], code, "body_range 应恰好覆盖代码体");
        assert_ne!(body_range, fence_range);

        let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
        let mut m = ApproxMeasurer;
        let laid = layout_code_block(
            lang.as_deref(), code, fence_range, body_range, 600.0, 16.0, "复制", &theme, &mut m,
        );
        // 锚点数 ≥ 代码体字符数（每行首一个 + 每字符一个，等宽合并会去重）。
        assert!(laid.anchors.len() >= code.chars().count(), "锚点数 {} 应覆盖全部字符", laid.anchors.len());
        // 首锚点字节 == 代码体首字节（旧实现指向围栏行首）。
        assert_eq!(laid.anchors[0].source_byte, body_range.start);
        // 锚点字节单调不减，且全部落在 body_range 内。
        for w in laid.anchors.windows(2) {
            assert!(w[0].source_byte <= w[1].source_byte, "锚点字节应单调");
        }
        assert!(laid.anchors.iter().all(|a| a.source_byte >= body_range.start && a.source_byte <= body_range.end));
        // 第二行首个锚点的 y 应大于第一行（行间有行高）。
        let first_row_y = laid.anchors[0].y;
        let second_row = laid.anchors.iter().find(|a| a.source_byte == body_range.start + "fn main() {}\n".len()).unwrap();
        assert!(second_row.y > first_row_y, "第二行锚点应在更低的屏幕位置");
        // 同行内锚点 x 不减（行首锚与首字符锚 x 相等，其后逐字符推进）。
        let row0: Vec<_> = laid.anchors.iter().filter(|a| a.y == first_row_y).collect();
        assert!(row0.len() >= "fn main() {}".chars().count(), "第一行应有逐字符锚点");
        for w in row0.windows(2) {
            assert!(w[0].x <= w[1].x, "同行锚点 x 应单调不减");
        }
        assert!(row0.first().unwrap().x < row0.last().unwrap().x, "行首到行尾 x 必须推进");
    }
}
