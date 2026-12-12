//! 行内词素切分、CJK 避头尾断词、词宽测量与图元平移辅助函数。

use crate::items::{DisplayItem, FontRole, TextMeasurer};
use markdown::ast::{InlineContent, InlineExtra, InlineStyle};
use unicode_segmentation::UnicodeSegmentation;

/// 行首禁则标点（不应出现在行首）。
pub(crate) fn no_line_start(s: &str) -> bool {
    matches!(
        s,
        "，" | "。" | "！" | "？" | "；" | "：" | "、" | "）" | "】" | "》" | "」" | "』" | "”" | "’"
            | "," | "." | "!" | "?" | ";" | ":" | ")" | "]" | "}"
    )
}

/// 行尾禁则标点（不应留在行尾被断开）。
pub(crate) fn no_line_end(s: &str) -> bool {
    matches!(s, "（" | "【" | "《" | "「" | "『" | "“" | "‘" | "(" | "[" | "{")
}

pub(crate) fn font_for_style(st: InlineStyle, default_bold: bool) -> FontRole {
    if st.code {
        FontRole::Mono
    } else if st.math {
        FontRole::Math
    } else {
        let bold = st.bold || default_bold;
        match (bold, st.italic) {
            (true, true) => FontRole::ProseBoldItalic,
            (true, false) => FontRole::ProseBold,
            (false, true) => FontRole::ProseItalic,
            (false, false) => FontRole::Prose,
        }
    }
}

pub(crate) fn token_size(style: InlineStyle, base_size: f32) -> f32 {
    if style.superscript || style.subscript {
        base_size * 0.75
    } else if style.code {
        base_size * 0.88
    } else {
        base_size
    }
}

pub(crate) struct StyledToken {
    pub(crate) text: String,
    pub(crate) byte_start: usize,
    pub(crate) style: InlineStyle,
    pub(crate) extra: InlineExtra,
}

pub(crate) fn split_into_words(content: &InlineContent) -> Vec<Vec<StyledToken>> {
    let mut tokens = Vec::new();
    let text = &content.text;
    if text.is_empty() {
        return Vec::new();
    }

    for (byte_idx, grapheme) in text.grapheme_indices(true) {
        let mut style = InlineStyle::default();
        let mut extra = InlineExtra::None;
        for run in &content.runs {
            if byte_idx >= run.byte_range.start && byte_idx < run.byte_range.end {
                if run.extra == InlineExtra::None {
                    style = run.style;
                } else {
                    extra = run.extra.clone();
                    style.bold |= run.style.bold;
                    style.italic |= run.style.italic;
                    style.strike |= run.style.strike;
                    style.code |= run.style.code;
                    style.highlight |= run.style.highlight;
                    style.marker |= run.style.marker;
                }
                style.soft_break |= run.style.soft_break;
            }
        }
        tokens.push(StyledToken {
            text: grapheme.to_string(),
            byte_start: byte_idx,
            style,
            extra,
        });
    }

    let mut words: Vec<Vec<StyledToken>> = Vec::new();
    let mut cur_word: Vec<StyledToken> = Vec::new();
    for tok in tokens {
        if tok.text == "\n" {
            if !cur_word.is_empty() {
                words.push(std::mem::take(&mut cur_word));
            }
            words.push(vec![tok]);
            continue;
        }
        let is_ascii_word = tok.text.len() == 1
            && tok.text.as_bytes()[0].is_ascii_alphanumeric()
            && !tok.style.math;
        let is_cjk = tok.text.chars().next().is_some_and(|c| c > '\u{00ff}');
        // 公式词自包含：公式字符累成同一个词（数学排版只对「整词都是数学」
        // 生效），任何非数学词素都不得并入——否则 `$…$。` 的句号粘进公式词，
        // 公式回退为 TeX 原文显示。
        let after_math = cur_word.last().is_some_and(|t| t.style.math);
        if tok.style.math {
            if !after_math && !cur_word.is_empty() {
                words.push(std::mem::take(&mut cur_word));
            }
            cur_word.push(tok);
        } else if is_ascii_word {
            let same_extra = |t: &StyledToken| {
                t.extra != markdown::ast::InlineExtra::None && t.extra == tok.extra
            };
            let cont = cur_word.last().is_some_and(|t| {
                if same_extra(t) {
                    // `#welcome` 的 `w` 承接 `#`（Tag run 的延续）：同 extra
                    // 词素不因「上一个不是字母数字」而断行。
                    return true;
                }
                !t.style.math && t.text.bytes().all(|b| b.is_ascii_alphanumeric())
            });
            if !cont && !cur_word.is_empty() {
                words.push(std::mem::take(&mut cur_word));
            }
            cur_word.push(tok);
        } else if is_cjk {
            // 标签 / 链接词素不与前后文字断开：`#welcome` 折行时 `#` 与
            // `welcome` 必须同行（断成两半只剩 `welcome` 有底色）。
            let sticky = cur_word
                .last()
                .is_some_and(|t| {
                    t.extra != markdown::ast::InlineExtra::None
                        && t.extra == tok.extra
                });
            if !sticky
                && !cur_word.is_empty()
                && (after_math
                    || (!no_line_start(&tok.text) && !no_line_end(&cur_word.last().unwrap().text)))
            {
                words.push(std::mem::take(&mut cur_word));
            }
            cur_word.push(tok);
        } else {
            let sticky = cur_word
                .last()
                .is_some_and(|t| {
                    t.extra != markdown::ast::InlineExtra::None
                        && t.extra == tok.extra
                });
            if !sticky
                && !cur_word.is_empty()
                && (after_math
                    || (!no_line_start(&tok.text) && !no_line_end(&cur_word.last().unwrap().text)))
            {
                words.push(std::mem::take(&mut cur_word));
            }
            cur_word.push(tok);
            if !no_line_end(&cur_word.last().unwrap().text) && !sticky {
                words.push(std::mem::take(&mut cur_word));
            }
        }
    }
    if !cur_word.is_empty() {
        words.push(cur_word);
    }
    words
}

pub(crate) fn measure_word_width(
    word: &[StyledToken],
    base_size: f32,
    default_bold: bool,
    measurer: &mut dyn TextMeasurer,
) -> f32 {
    let mut total = 0.0f32;
    let mut seg = String::new();
    let mut seg_key: Option<(FontRole, f32)> = None;
    for t in word {
        if t.text == "\u{FFFC}" {
            if let Some((r, sz)) = seg_key.take() {
                total += measurer.measure_width(&seg, r, sz);
                seg.clear();
            }
            total += 120.0;
            continue;
        }
        let key = (font_for_style(t.style, default_bold), token_size(t.style, base_size));
        if seg_key == Some(key) {
            seg.push_str(&t.text);
        } else {
            if let Some((r, sz)) = seg_key.take() {
                total += measurer.measure_width(&seg, r, sz);
                seg.clear();
            }
            seg_key = Some(key);
            seg.push_str(&t.text);
        }
    }
    if let Some((r, sz)) = seg_key {
        total += measurer.measure_width(&seg, r, sz);
    }
    total
}

pub(crate) fn translate_item(item: &mut DisplayItem, dx: f32, dy: f32) {
    match item {
        DisplayItem::FillRect { rect, .. }
        | DisplayItem::StrokeRect { rect, .. }
        | DisplayItem::ImageBox { rect, .. } => *rect = rect.translate(dx, dy),
        DisplayItem::Line { x1, y1, x2, y2, .. } => {
            *x1 += dx;
            *y1 += dy;
            *x2 += dx;
            *y2 += dy;
        }
        DisplayItem::Polyline { points, .. } => {
            for p in points {
                p.0 += dx;
                p.1 += dy;
            }
        }
        DisplayItem::ArcSector { cx, cy, .. } => {
            *cx += dx;
            *cy += dy;
        }
        DisplayItem::TextRun { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use markdown::ast::{MdBlock, parse_document};

    fn words_of(md: &str) -> Vec<String> {
        let doc = parse_document(md, false);
        let MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("expected paragraph") };
        split_into_words(c)
            .iter()
            .map(|w| w.iter().map(|t| t.text.as_str()).collect::<String>())
            .collect()
    }

    /// 一条公式必须是**一个**词：数学排版只对「整词都是数学」的词生效。
    ///
    /// 回归：曾把条件写成「每个公式字符都另起一词」，`$x^2$` 被拆成 `x` / `^` / `2`
    /// 逐字符送进排版器，页面上显示成带 `^` 的 TeX 原文，`\frac` 更是被打散成
    /// 单个字母。
    #[test]
    fn inline_math_is_one_word() {
        assert_eq!(words_of("a $x^2$ b\n"), vec!["a", " ", "x^2", " ", "b"]);
        assert_eq!(
            words_of("A $x = \\frac{-b}{2a}$。B\n"),
            vec!["A", " ", "x = \\frac{-b}{2a}", "。", "B"]
        );
        assert_eq!(
            words_of("行内公式 $e^{i\\pi} + 1 = 0$ 结束。\n"),
            vec!["行", "内", "公", "式", " ", "e^{i\\pi} + 1 = 0", " ", "结", "束。"]
        );
    }

    /// 公式后的句号不并入公式词（否则「整词都是数学」失效，公式回退为 TeX 原文）。
    #[test]
    fn punctuation_after_math_starts_a_new_word() {
        let words = words_of("$x^2$。\n");
        assert_eq!(words, vec!["x^2", "。"]);
        let words = words_of("$x^2$, tail\n");
        assert_eq!(words, vec!["x^2", ",", " ", "tail"]);
    }
}
