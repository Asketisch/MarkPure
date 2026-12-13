//! 行号栏数据：把排版块的光标锚点归并成「每个视觉行一个源码行号」。
//!
//! 行号一律是**源码行号**（与状态栏 `Ln`、源码模式一致），不是另编的视觉行号。

use crate::items::LaidBlock;
use std::collections::BTreeMap;

/// 行号栏里的一个行号。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GutterEntry {
    /// 源码行号（1 起）。
    pub line: usize,
    /// 该行首个可定位字符所在视觉行的顶端（块内坐标）。
    pub y: f32,
    /// 该视觉行的行高。
    pub h: f32,
}

/// 两个锚点顶边相差小于它即视为同一视觉行。
const SAME_ROW_EPSILON: f32 = 4.0;

/// 把一个排版块的锚点归并为行号条目（按视觉行自上而下）。
///
/// - 每个源码行只在其**首个可定位字符**所在的视觉行出现：自动折行的续行不编号。
/// - 一个视觉行只放一个行号：多个源码行挤在同一视觉行时（软换行折成空格的
///   预览 / 导出排版）保留最小的行号。
/// - 没有任何锚点的源码行（空行、表格分隔线、代码围栏）不产生条目——行号在此
///   跳号，读者由此知道中间有空行或纯语法行。
/// - 行号必须大于 `min_line`，调用方逐块传入上一块的末行号即可保证全篇递增。
///
/// `line_of_byte` 把源码字节偏移换成 1 起的行号。
pub fn block_gutter_entries(
    block: &LaidBlock,
    line_of_byte: impl Fn(usize) -> usize,
    min_line: usize,
) -> Vec<GutterEntry> {
    // 源码行 → 该行最靠上的锚点。
    let mut first_row: BTreeMap<usize, (f32, f32)> = BTreeMap::new();
    for a in &block.anchors {
        let line = line_of_byte(a.source_byte);
        match first_row.get(&line) {
            Some(&(y, _)) if y <= a.y => {}
            _ => {
                first_row.insert(line, (a.y, a.h));
            }
        }
    }

    let mut out = Vec::new();
    let mut last_y = f32::NEG_INFINITY;
    for (line, (y, h)) in first_row {
        if line <= min_line || (y - last_y).abs() < SAME_ROW_EPSILON {
            continue;
        }
        out.push(GutterEntry { line, y, h });
        last_y = y;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{ApproxMeasurer, CaretAnchor};
    use crate::{LayoutCache, TypesetLabels, TypesetOptions, layout_document};
    use markdown::ast::parse_document;
    use mt_core::config::TextWidth;
    use mt_core::theme::{ThemeId, builtin_theme};
    use std::collections::HashSet;

    /// 用文档自身的换行位置把字节换成行号（1 起），等价于宿主的 `byte_to_line`。
    fn line_fn(md: &str) -> impl Fn(usize) -> usize + '_ {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(md.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i + 1))
            .collect();
        move |byte| starts.partition_point(|&s| s <= byte)
    }

    fn lay<'a>(md: &'a str, line_soft_breaks: bool) -> (crate::LaidDocument, impl Fn(usize) -> usize + 'a) {
        let doc = parse_document(md, false);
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
            labels: TypesetLabels::default(),
            gutter_width: 0.0,
            line_soft_breaks,
            visible_y: 0.0..f32::MAX,
        };
        (layout_document(&doc, &opts, &mut cache, &mut ApproxMeasurer), line_fn(md))
    }

    /// 全篇行号条目（块顶偏移已换成文档坐标）。
    fn entries(laid: &crate::LaidDocument, line_of_byte: &dyn Fn(usize) -> usize) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        let mut min_line = 0;
        for (bi, block) in laid.blocks.iter().enumerate() {
            for e in block_gutter_entries(block, line_of_byte, min_line) {
                min_line = e.line;
                out.push((e.line, laid.tops[bi] + e.y));
            }
        }
        out
    }

    fn anchor(byte: usize, y: f32) -> CaretAnchor {
        CaretAnchor { source_byte: byte, x: 10.0, y, h: 20.0 }
    }

    /// 一组锚点覆盖了多少个视觉行（顶边相差 ≥ 4px 算不同行）。
    fn visual_rows(anchors: &[CaretAnchor]) -> usize {
        let mut tops: Vec<f32> = Vec::new();
        for a in anchors {
            if !tops.iter().any(|t| (t - a.y).abs() < 4.0) {
                tops.push(a.y);
            }
        }
        tops.len()
    }

    #[test]
    fn each_source_line_gets_its_own_number_when_soft_breaks_are_lines() {
        let (laid, lf) = lay("# 标题\n\n第一行文字\n第二行折行内容\n第三行结束\n", true);
        let got = entries(&laid, &lf);
        let lines: Vec<usize> = got.iter().map(|(l, _)| *l).collect();
        // 空行（第 2 行）没有可定位字符，行号跳号。
        assert_eq!(lines, vec![1, 3, 4, 5], "每个源码行一行号，空行跳号");
        for w in got.windows(2) {
            assert!(w[1].1 > w[0].1, "行号应随视觉行自上而下: {got:?}");
        }
    }

    #[test]
    fn collapsed_soft_breaks_keep_the_first_line_number() {
        // 预览 / 导出排版：软换行折成空格，三行源码挤在同一视觉行。
        let (laid, lf) = lay("第一行文字\n第二行折行内容\n第三行结束\n", false);
        assert_eq!(visual_rows(&laid.blocks[0].anchors), 1);
        let lines: Vec<usize> = entries(&laid, &lf).into_iter().map(|(l, _)| l).collect();
        assert_eq!(lines, vec![1], "同一视觉行只保留最小行号");
    }

    #[test]
    fn wrapped_continuation_rows_are_not_numbered() {
        // 一行很长的源码在窄视口折成多个视觉行：只在首个视觉行编号。
        let md = "这是一段很长的文字需要折行处理继续写更多内容直到超过一行还要更长一些才行\n第二段\n";
        let doc = parse_document(md, false);
        let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
        let folded = HashSet::new();
        let mut cache = LayoutCache::default();
        let opts = TypesetOptions {
            viewport_width: 260.0,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 1,
            live_override: None,
            folded_headings: &folded,
            labels: TypesetLabels::default(),
            gutter_width: 0.0,
            line_soft_breaks: true,
            visible_y: 0.0..f32::MAX,
        };
        let laid = layout_document(&doc, &opts, &mut cache, &mut ApproxMeasurer);
        let rows = visual_rows(&laid.blocks[0].anchors);
        assert!(rows >= 2, "长段落应折成多行（实际 {rows}）");
        let lines: Vec<usize> = entries(&laid, &line_fn(md)).into_iter().map(|(l, _)| l).collect();
        assert_eq!(lines, vec![1, 2], "续行不编号");
    }

    #[test]
    fn lists_tables_and_code_number_their_source_lines() {
        let md = "- 甲\n- 乙\n\n| 列一 | 列二 |\n| --- | --- |\n| 1 | 2 |\n\n```rust\nfn a() {}\nfn b() {}\n```\n";
        let (laid, lf) = lay(md, true);
        let lines: Vec<usize> = entries(&laid, &lf).into_iter().map(|(l, _)| l).collect();
        // 1-2 列表项；3 空行跳过；4 表头；5 分隔线跳过；6 表体；
        // 7 空行跳过；8 ```rust 围栏跳过；9-10 代码；11 ``` 围栏跳过。
        assert_eq!(lines, vec![1, 2, 4, 6, 9, 10]);
    }

    #[test]
    fn entries_increase_across_blocks_and_skip_stale_ones() {
        // 锚点故意不按行号排列：行号仍按源码行升序输出。
        let block = LaidBlock { anchors: vec![anchor(30, 40.0), anchor(0, 0.0), anchor(15, 20.0)], ..Default::default() };
        let lf = |byte: usize| byte / 15 + 1;
        assert_eq!(
            block_gutter_entries(&block, lf, 0),
            vec![
                GutterEntry { line: 1, y: 0.0, h: 20.0 },
                GutterEntry { line: 2, y: 20.0, h: 20.0 },
                GutterEntry { line: 3, y: 40.0, h: 20.0 },
            ]
        );
        // 上一块已编到第 3 行：本块若在第 3 行还有锚点，不得再编一次。
        let next = LaidBlock { anchors: vec![anchor(30, 0.0), anchor(45, 25.0)], ..Default::default() };
        let got = block_gutter_entries(&next, lf, 3);
        assert_eq!(got.iter().map(|e| e.line).collect::<Vec<_>>(), vec![4], "行号必须大于上一块的末行号");
    }

    #[test]
    fn shed_block_has_no_entries() {
        let mut block = LaidBlock::default();
        block.shed_items();
        assert!(block_gutter_entries(&block, |_| 1, 0).is_empty());

    }
}
