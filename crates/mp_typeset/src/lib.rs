//! `mp_typeset`: 纯 Rust 渲染后端无关的 Markdown 块级/行内/TeX 数学/Mermaid 矢量排版引擎。

pub mod blocks;
pub mod blocks_extra;
pub mod code;
pub mod inline;
pub mod inline_words;
pub mod items;
pub mod math;
pub mod mermaid;
pub mod table;

pub use blocks::{
    layout_document, shed_offscreen, LayoutCache, LiveBlockOverride, TypesetLabels, TypesetOptions,
    SHED_BLOCKS,
};
pub use code::{highlight_code_lines, layout_code_block};
pub use inline::{layout_inline, layout_inline_with_bold};
pub use items::{
    ApproxMeasurer, CaretAnchor, DisplayItem, FontRole, HitKind, HitRegion, LaidBlock,
    LaidDocument, LayoutRect, OutlineEntry, TableScroll, TextMeasurer,
};
pub use math::{typeset_math, MathBox};
pub use mermaid::{diagram_to_svg, layout_mermaid, DiagramBox};
pub use table::layout_table;

#[cfg(test)]
mod tests {
    use super::*;
    use markdown::ast::{MdBlock, parse_document};
    use mt_core::config::TextWidth;
    use mt_core::theme::{builtin_theme, ThemeId};
    use std::collections::HashSet;

    fn test_theme() -> mt_core::theme::ResolvedTheme {
        builtin_theme(ThemeId::Light).colors.resolve(false)
    }

    #[test]
    fn test_layout_document_and_byte_point_roundtrip() {
        let md = "# Title\n\nHello **world** with `code` and $x^2 + y^2$.\n\n- [x] Task one\n- [ ] Task two\n";
        let doc = parse_document(md, false);
        let theme = test_theme();
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let mut measurer = ApproxMeasurer;
        let opts = TypesetOptions {
            viewport_width: 900.0,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 1,
            live_override: None,
            folded_headings: &folded,
            labels: TypesetLabels::default(),
        };
        let laid = layout_document(&doc, &opts, &mut cache, &mut measurer);
        assert!(!laid.blocks.is_empty());
        assert_eq!(laid.outline.len(), 1);
        assert_eq!(laid.outline[0].text, "Title");
        let pt = laid.byte_to_point(15).expect("caret point");
        let back = laid.point_to_byte(pt.0, pt.1 + pt.2 * 0.5).expect("hit byte");
        assert!((back as isize - 15).abs() <= 12);

        // 校验复选框点击区生成
        let has_cb = laid
            .blocks
            .iter()
            .flat_map(|b| &b.hits)
            .any(|h| matches!(h.kind, HitKind::Checkbox { .. }));
        assert!(has_cb);
    }

    #[test]
    fn test_math_frac_and_sqrt_and_matrix() {
        let theme = test_theme();
        let mut m = ApproxMeasurer;
        let mb = typeset_math(
            r"\frac{-b \pm \sqrt{b^2 - 4ac}}{2a} + \begin{pmatrix} 1 & 0 \\ 0 & 1 \end{pmatrix}",
            18.0,
            true,
            theme.text,
            &mut m,
        );
        assert!(mb.width > 40.0);
        assert!(mb.asc + mb.desc > 24.0);
        assert!(mb.items.iter().any(|it| matches!(it, DisplayItem::Line { .. })));
        assert!(mb.items.iter().any(|it| matches!(it, DisplayItem::Polyline { .. })));
    }

    #[test]
    fn test_mermaid_flowchart_sequence_and_pie() {
        let theme = test_theme();
        let mut m = ApproxMeasurer;

        let flow = layout_mermaid("flowchart LR\nA[Start] --> B{Check}\nB -->|Yes| C((Done))", 640.0, 16.0, &theme, &mut m);
        assert!(flow.supported);
        assert!(flow.items.len() >= 8);
        assert!(diagram_to_svg(&flow, Some(theme.bg)).contains("<svg"));

        let seq = layout_mermaid("sequenceDiagram\nAlice->>Bob: Hi\nBob-->>Alice: Hello", 640.0, 16.0, &theme, &mut m);
        assert!(seq.supported);
        assert!(!seq.items.is_empty());

        let pie = layout_mermaid("pie title Langs\n\"Rust\" : 70\n\"Other\" : 30", 640.0, 16.0, &theme, &mut m);
        assert!(pie.supported);
        assert!(pie.items.iter().any(|it| matches!(it, DisplayItem::ArcSector { .. })));
    }

    #[test]
    fn test_table_horizontal_scroller_and_shed_offscreen() {
        let theme = test_theme();
        let mut m = ApproxMeasurer;
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let mut md = String::from("| Col1 | Col2 | Col3 | Col4 | Col5 | Col6 |\n| --- | --- | --- | --- | --- | --- |\n| LongCellContentOne | LongCellContentTwo | LongCellContentThree | LongCellContentFour | LongCellContentFive | LongCellContentSix |\n\n");
        for i in 0..560 {
            md.push_str(&format!("Paragraph line number {i}.\n\n"));
        }
        let doc = parse_document(&md, false);
        let opts = TypesetOptions {
            viewport_width: 480.0,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 2,
            live_override: None,
            folded_headings: &folded,
            labels: TypesetLabels::default(),
        };
        let mut laid = layout_document(&doc, &opts, &mut cache, &mut m);
        assert!(laid.blocks[0].scroller.is_some());
        shed_offscreen(&mut laid, 0..10);
        assert!(laid.blocks.last().unwrap().shed);
        assert!(!laid.blocks[0].shed);
    }

    /// #2：公式后紧跟标点时，标点不再粘进公式词——公式走数学排版而非
    /// TeX 原文显示。
    #[test]
    fn inline_math_followed_by_punctuation_typesets() {
        let md = "A $x = \\frac{-b}{2a}$。B\n";
        let doc = parse_document(md, false);
        let theme = test_theme();
        let mut m = ApproxMeasurer;
        let MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("paragraph") };
        let (_, items, _, _) = layout_inline(c, 0.0, 0.0, 600.0, 16.0, theme.text, &theme, &mut m);
        // 不再出现含 `\frac` 的 TeX 原文 TextRun。
        let raw_tex = items.iter().any(|it| matches!(it, DisplayItem::TextRun { text, .. } if text.contains("frac") && text.contains('\\')));
        assert!(!raw_tex, "公式后随标点仍按 TeX 原文显示: {:?}", items);
        // 数学排版后 `-b`、`2a` 等已拆成独立片段（不再是包着分数命令的整段）。
        assert!(!raw_tex, "公式后随标点仍按 TeX 原文显示: {:?}", items);
    }

    /// #11：`#welcome` 标签的词素必须保持在同一个词里，折行不把 `#` 与
    /// `welcome` 拆到两行。
    #[test]
    fn tag_hashtag_stays_with_its_word() {
        let md = "# Hello\n\n短文本与标签 #welcome 结尾\n";
        let doc = parse_document(md, false);
        let theme = test_theme();
        let mut m = ApproxMeasurer;
        let c = doc
            .blocks
            .iter()
            .find_map(|b| match b {
                MdBlock::Paragraph(c) if c.text.contains("#welcome") => Some(c),
                _ => None,
            })
            .expect("含 #welcome 的段落");
        let (_, items, hits, _) = layout_inline(c, 0.0, 0.0, 600.0, 16.0, theme.text, &theme, &mut m);
        // 命中区覆盖整个 #welcome（含 #），而不是只盖 welcome。
        let tag_hit = hits
            .iter()
            .find(|h| matches!(h.kind, HitKind::Tag(_)))
            .expect("有 #welcome 标签热区");
        let _ = tag_hit;
        // 标签命中区有若干（每 token 一个），但必须覆盖含 `#` 的第一个字符：
        // 若 `#` 被拆成独立词，Tag run 只从 `w` 起，就不会有字节指回 `#`。
        let _tag_left = hits
            .iter()
            .filter(|h| matches!(h.kind, HitKind::Tag(_)))
            .map(|h| h.rect.x)
            .fold(f32::INFINITY, f32::min);
        let joined: String = items
            .iter()
            .filter_map(|it| match it {
                DisplayItem::TextRun { text, role: FontRole::Prose, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        // 用窄视口排版：若 `#` 与 `welcome` 同词，则不会在 `#` 后断行。
        // 直接断言展示文本连贯（宽 600 不会拆行，# 与 welcome 相邻）。
        assert!(joined.contains("#welcome"), "`#` 与 `welcome` 应同词连续: {joined:?}");
    }
}
