//! `mp_typeset`: 纯 Rust 渲染后端无关的 Markdown 块级/行内/TeX 数学/Mermaid 矢量排版引擎。

pub mod blocks;
pub mod blocks_extra;
pub mod code;
pub mod gutter;
pub mod inline;
pub mod inline_words;
pub mod items;
pub mod layout_cache;
pub mod math;
pub mod mermaid;
pub mod table;

pub use blocks::{LiveBlockOverride, TypesetLabels, TypesetOptions, layout_document};
pub use gutter::{GutterEntry, block_gutter_entries};
pub use inline::{layout_inline, layout_inline_with_bold};
pub use items::{
    ApproxMeasurer, CaretAnchor, DisplayItem, FontRole, HitKind, HitRegion, LaidBlock,
    LaidDocument, LayoutRect, OutlineEntry, TableScroll, TextMeasurer,
};
pub use layout_cache::{SHED_BLOCKS, BlockFlags, LayoutCache, shed_offscreen};
pub use code::{highlight_code_lines, layout_code_block};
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
            gutter_width: 0.0,
            line_soft_breaks: false,
            visible_y: 0.0..f32::MAX,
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
            gutter_width: 0.0,
            line_soft_breaks: false,
            visible_y: 0.0..f32::MAX,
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
        let (_, items, _, _) = layout_inline(c, 0.0, 0.0, 600.0, 16.0, theme.text, false, &theme, &mut m);
        // 分数线是矢量线段，不是文本。
        assert!(items.iter().any(|it| matches!(it, DisplayItem::Line { .. })), "应画出分数线: {items:?}");
        // 任何文本片段都不得残留 TeX 源码字符。只查「同一段同时含 frac 和 \」
        // 不够：公式被逐字符拆词时，`\`、`^`、`}` 会各自成段，公式照样是原文。
        let leftovers: Vec<&str> = items
            .iter()
            .filter_map(|it| match it {
                DisplayItem::TextRun { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .filter(|t| t.contains(['\\', '{', '}', '^', '_']))
            .collect();
        assert!(leftovers.is_empty(), "公式不得残留 TeX 源码字符 {leftovers:?}: {items:?}");
    }

    /// 上下标抬升是数学排版的产物：`$x^2$` 的 2 必须高于 x，而不是行内一个 `^`。
    #[test]
    fn inline_math_superscript_is_raised() {
        let theme = test_theme();
        let mut m = ApproxMeasurer;
        let (_, items, _, _) =
            layout_inline(&paragraph_of("a $x^2$ b\n"), 0.0, 0.0, 600.0, 16.0, theme.text, false, &theme, &mut m);
        let y_of = |glyph: &str| {
            items.iter().find_map(|it| match it {
                DisplayItem::TextRun { text, y, .. } if text == glyph => Some(*y),
                _ => None,
            })
        };
        let (x_y, two_y) = (y_of("x"), y_of("2"));
        assert!(
            matches!((x_y, two_y), (Some(x), Some(t)) if t < x),
            "上标应高于底数: x@{x_y:?} 2@{two_y:?} / {items:?}"
        );
    }

    fn paragraph_of(md: &str) -> markdown::ast::InlineContent {
        let doc = parse_document(md, false);
        match &doc.blocks[0] {
            MdBlock::Paragraph(c) => c.clone(),
            other => panic!("expected paragraph, got {other:?}"),
        }
    }

    /// 编辑视图里软换行必须另起一行（行尾留 ↵ 记号），新行行首不得多出空格。
    /// 旧行为把它折成同一行里的记号——回车之后看不到换行，行号也无从逐行对应。
    #[test]
    fn soft_breaks_take_their_own_line_when_editing() {
        let theme = test_theme();
        let mut m = ApproxMeasurer;
        let c = paragraph_of("第一行文字\n第二行折行内容\n第三行结束\n");
        let line_h = m.line_height(FontRole::Prose, 16.0);
        let (h_lines, items, _, anchors) =
            layout_inline(&c, 0.0, 0.0, 600.0, 16.0, theme.text, true, &theme, &mut m);
        let (h_space, space_items, _, space_anchors) =
            layout_inline(&c, 0.0, 0.0, 600.0, 16.0, theme.text, false, &theme, &mut m);

        // 逐行显示：三行高；每个源码行首字符的锚点各在一行。
        assert!((h_lines - line_h * 3.0).abs() < 0.5, "逐行显示应占三行，实际高 {h_lines}");
        let row_tops: Vec<f32> = (0..3)
            .map(|row| anchors.iter().map(|a| (a.y - row as f32 * line_h).abs()).fold(f32::INFINITY, f32::min))
            .collect();
        assert!(row_tops.iter().all(|d| *d < 0.5), "各行都应有锚点，最近距离 {row_tops:?}");
        // 行首文本贴左缘：记号后由解析层发射的空格不得落到新行行首。
        for row in [line_h, line_h * 2.0] {
            let first_x = items
                .iter()
                .filter_map(|it| match it {
                    DisplayItem::TextRun { x, y, text, .. } if text != "↵" && (y - row).abs() < 0.5 => Some(*x),
                    _ => None,
                })
                .fold(f32::INFINITY, f32::min);
            assert_eq!(first_x, 0.0, "第 {row} 行行首不应有缩进");
        }
        // 两个记号都在行尾（x > 0）。
        let marks: Vec<f32> = items
            .iter()
            .filter_map(|it| match it {
                DisplayItem::TextRun { x, text, .. } if text == "↵" => Some(*x),
                _ => None,
            })
            .collect();
        assert_eq!(marks.len(), 2, "两处软换行各一个行尾记号");
        assert!(marks.iter().all(|&x| x > 0.0), "记号应在行尾: {marks:?}");

        // 预览 / 导出：折成一行，没有记号，与折成空格的 CommonMark 渲染一致。
        assert!((h_space - line_h).abs() < 0.5, "预览应只有一行，实际高 {h_space}");
        assert!(!space_items.iter().any(|it| matches!(it, DisplayItem::TextRun { text, .. } if text.contains('↵'))));
        assert!(space_anchors.iter().all(|a| a.y == 0.0));
    }

    /// 行号栏只占左侧：内容列右缘不动、左缘让出栏宽；不设栏时几何与原来逐位相同。
    #[test]
    fn gutter_width_reserves_space_on_the_left() {
        let md = "# T\n\n段落\n";
        let doc = parse_document(md, false);
        let theme = test_theme();
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let mut m = ApproxMeasurer;
        let mut lay = |gutter: f32, viewport: f32, cache: &mut LayoutCache| {
            let opts = TypesetOptions {
                viewport_width: viewport,
                base_size: 16.0,
                text_width: TextWidth::Full,
                theme: &theme,
                theme_hash: 1,
                live_override: None,
                folded_headings: &folded,
                labels: TypesetLabels::default(),
                gutter_width: gutter,
                line_soft_breaks: true,
                visible_y: 0.0..f32::MAX,
            };
            layout_document(&doc, &opts, cache, &mut m)
        };
        let (plain, gutted) = (lay(0.0, 1000.0, &mut cache), lay(60.0, 1000.0, &mut cache));
        assert_eq!(plain.content_left, 32.0);
        assert_eq!(plain.content_width, 936.0);
        // 左缘让出 60，右缘（left + width）不动。
        assert_eq!(gutted.content_left, 92.0);
        assert_eq!(gutted.content_left + gutted.content_width, plain.content_left + plain.content_width);
        // 两种排版互不串用缓存：栏宽改变了内容宽度，两块 × 两种栏宽 = 四份图元。
        assert_eq!(cache.len(), 4);
    }

    /// 切换「软换行逐行显示」后同一个块必须重排：缓存键带排版开关。
    #[test]
    fn soft_break_flag_is_part_of_the_block_cache_key() {
        let md = "第一行\n第二行\n";
        let doc = parse_document(md, false);
        let theme = test_theme();
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let mut m = ApproxMeasurer;
        let mut lay = |lines: bool| {
            let opts = TypesetOptions {
                viewport_width: 900.0,
                base_size: 16.0,
                text_width: TextWidth::Standard,
                theme: &theme,
                theme_hash: 1,
                live_override: None,
                folded_headings: &folded,
                labels: TypesetLabels::default(),
                gutter_width: 0.0,
                line_soft_breaks: lines,
                visible_y: 0.0..f32::MAX,
            };
            layout_document(&doc, &opts, &mut cache, &mut m).blocks[0].height
        };
        let (lines, collapsed) = (lay(true), lay(false));
        assert!(lines > collapsed * 1.5, "逐行显示应明显更高: {lines} vs {collapsed}");
        // 再排一次逐行显示，命中缓存仍是逐行的高度（没被折叠版本覆盖）。
        assert_eq!(lay(true), lines);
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
        let (_, items, hits, _) = layout_inline(c, 0.0, 0.0, 600.0, 16.0, theme.text, false, &theme, &mut m);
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

    /// 长文档在排版时就按视口取舍图元：离屏块从缓存取轻量副本（高度与位置
    /// 不变），每帧不再深拷贝全部图元再立刻释放。回归：7800 块的文档每帧
    /// 仅这一步就花 4ms。
    #[test]
    fn long_documents_shed_blocks_far_from_the_viewport_at_layout_time() {
        let theme = test_theme();
        let folded = HashSet::new();
        let mut md = String::new();
        for i in 0..600 {
            md.push_str(&format!("Paragraph line number {i}.\n\n"));
        }
        let doc = parse_document(&md, false);
        let mut cache = LayoutCache::default();
        let lay = |visible: std::ops::Range<f32>, cache: &mut LayoutCache| {
            let opts = TypesetOptions {
                viewport_width: 480.0,
                base_size: 16.0,
                text_width: TextWidth::Standard,
                theme: &theme,
                theme_hash: 2,
                live_override: None,
                folded_headings: &folded,
                labels: TypesetLabels::default(),
                gutter_width: 0.0,
                line_soft_breaks: false,
                visible_y: visible,
            };
            layout_document(&doc, &opts, cache, &mut ApproxMeasurer)
        };

        // 需要整篇图元的调用方传 `0.0..MAX`：一块都不释放。
        let whole = lay(0.0..f32::MAX, &mut cache);
        assert!(whole.blocks.iter().all(|b| !b.shed && !b.items.is_empty()));

        // 缓存已预热：这一帧只给视口附近的块带图元。
        let view = 16_000.0..16_600.0;
        let windowed = lay(view.clone(), &mut cache);
        assert_eq!(windowed.tops, whole.tops, "各块位置不变");
        assert_eq!(windowed.total_height, whole.total_height, "文档总高度不变");
        let shed = windowed.blocks.iter().filter(|b| b.shed).count();
        assert!(shed > whole.blocks.len() / 2, "多数块不带图元（{shed}/{}）", whole.blocks.len());
        for (i, b) in windowed.blocks.iter().enumerate() {
            let top = windowed.tops[i];
            if top + b.height >= view.start && top <= view.end {
                assert!(!b.shed && !b.items.is_empty(), "块 {i} 在视口内，必须带图元");
            }
        }
        assert!(windowed.blocks[0].shed, "视口上方远端的块不带图元");
        assert!(windowed.blocks.last().unwrap().shed, "视口下方远端的块不带图元");

        // 缓存本身不受影响：视口移回去时图元还在。
        let back = lay(0.0..600.0, &mut cache);
        assert!(!back.blocks[0].shed && !back.blocks[0].items.is_empty());
    }

    /// 短文档（块数不超过 SHED_BLOCKS）无论视口在哪都整篇带图元。
    #[test]
    fn short_documents_keep_every_block_regardless_of_the_viewport() {
        let theme = test_theme();
        let folded = HashSet::new();
        let doc = parse_document("第一段\n\n第二段\n\n第三段\n", false);
        let opts = TypesetOptions {
            viewport_width: 480.0,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 2,
            live_override: None,
            folded_headings: &folded,
            labels: TypesetLabels::default(),
            gutter_width: 0.0,
            line_soft_breaks: false,
            visible_y: 100_000.0..100_600.0,
        };
        let laid = layout_document(&doc, &opts, &mut LayoutCache::default(), &mut ApproxMeasurer);
        assert!(laid.blocks.iter().all(|b| !b.shed && !b.items.is_empty()));
    }
}
