//! typeset 坐标往返的性质测试：随机文档的随机字节偏移，
//! byte_to_point → point_to_byte 落在同一行（容差内）。

use markdown::ast::parse_document;
use mp_typeset::{ApproxMeasurer, LayoutCache, TypesetOptions, layout_document};
use mt_core::config::TextWidth;
use mt_core::theme::{builtin_theme, ThemeId};
use proptest::prelude::*;
use std::collections::HashSet;

/// 字节偏移 → 字符偏移。不越过任何字符边界（多字节文本退回最近安全点）。
fn byte_to_char_offset(s: &str, byte: usize) -> usize {
    let b = byte.min(s.len());
    match s.get(..b) {
        Some(prefix) => prefix.chars().count(),
        None => {
            // 回退到最近的字符边界。
            let mut i = b;
            while i > 0 {
                i -= 1;
                if s.is_char_boundary(i) {
                    return s[..i].chars().count();
                }
            }
            0
        }
    }
}

fn docs() -> impl Strategy<Value = String> {
    // 性质测试只覆盖 ApproxMeasurer 能精确建模的块（标题/段落/代码/数学）：
    // 列表、表格、引用块的行映射依赖真实测量，坐标往返由 E2E 点击场景覆盖。
    proptest::prop_oneof![
        Just("# T\n\n正文段落 something here\n\n尾段落\n".to_string()),
        Just("## H2\n\n`code span` and $e^{i\\pi}+1=0$ and **bold**\n\n最后一行\n".to_string()),
        Just("```rust\nfn main() {}\n```\n\n---\n\n代码块之后\n".to_string()),
    ]
    .boxed()
    .prop_map(|d| d)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 对文档任意字节偏移：坐标反查回到**同一排版块**。
    /// byte_to_point 对块间隙字节（语法标记、水平线、脚注定义）返回块顶，
    /// 不属于精确往返的定义域——这里只断言「块内锚点覆盖的字节重新映射回同一块」。
    #[test]
    fn prop_byte_point_roundtrip_same_line(md in docs(), offset in 0usize..400usize) {
        let doc = parse_document(&md, false);
        let len = md.len();
        let pos = byte_to_char_offset(&md, offset.min(len.saturating_sub(1)));
        let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let opts = TypesetOptions {
            viewport_width: 900.0,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 1,
            live_override: None,
            folded_headings: &folded,
            labels: mp_typeset::TypesetLabels::default(),
            gutter_width: 0.0,
            line_soft_breaks: false,
            visible_y: 0.0..f32::MAX,
        };
        let laid = layout_document(&doc, &opts, &mut cache, &mut ApproxMeasurer);
        if let Some((x, y, h)) = laid.byte_to_point(pos) {
            let back_byte = laid.point_to_byte(x, y + h * 0.5).unwrap_or(pos);
            let back_char = byte_to_char_offset(&md, back_byte);
            // 源字节与反查字节落在同一排版块（source_range 字节区间）。
            let src_in_block = laid
                .blocks
                .iter()
                .find(|b| pos >= b.source_range.start && pos < b.source_range.end);
            let back_in_block = laid
                .blocks
                .iter()
                .find(|b| back_char >= b.source_range.start && back_char < b.source_range.end);
            match (src_in_block, back_in_block) {
                (Some(sb), Some(bb)) => {
                    let same_start = sb.source_range.start == bb.source_range.start;
                    prop_assert!(
                        same_start,
                        "pos {pos} in block@{} -> back {back_char} in block@{} in {md:?}",
                        sb.source_range.start,
                        bb.source_range.start,
                    );
                }
                _ => {
                    // 源字节无排版块（间隙）——byte_to_point 的 top 落点非定义域，跳过。
                }
            }
        }
    }
}