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
    use markdown::ast::parse_document;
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
}
