//! 排版缓存与源码位置：缓存按内容做键，块在文档里的位置却会变（上面增删过内容、
//! 两段内容相同）。命中缓存拿到的块必须换到这次的位置上。
//!
//! 回归：在文档前部插入一段之后，下面各段的行号不跟着变（行号栏显示 `[1, 3, 5]`，
//! 应为 `[1, 3, 5, 7]`），点进去、按 ↑↓ 进去时光标落在旧字节上。

use markdown::ast::parse_document;
use mp_typeset::{ApproxMeasurer, HitKind, LayoutCache, LaidDocument, TypesetOptions, layout_document};
use mt_core::config::TextWidth;
use mt_core::theme::{ThemeId, builtin_theme};
use std::collections::HashSet;

fn layout(md: &str, cache: &mut LayoutCache) -> LaidDocument {
    let doc = parse_document(md, false);
    let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
    let folded = HashSet::new();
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
    layout_document(&doc, &opts, cache, &mut ApproxMeasurer)
}

/// 热缓存：同一个缓存先后排过 `before` 与 `after`。
/// 两份排版逐项一致（图元、热区、锚点、源区间、行号、块序号）。
fn same(a: &[mp_typeset::LaidBlock], b: &[mp_typeset::LaidBlock]) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

fn warm(before: &str, after: &str) -> LaidDocument {
    let mut cache = LayoutCache::default();
    layout(before, &mut cache);
    layout(after, &mut cache)
}

#[test]
fn cached_blocks_follow_their_new_position() {
    // 「- [ ]」在 before 里从字节 15 起、after 里从 20 起；但复选框热区记的是任务
    // 标记 `[`（TaskListMarker 事件的起点），不是 `-`：before 17、after 22。
    let after = "aaa\n\nfff\n\nbbb\n\nccc\n\n- [ ] 任务\n";
    let mut cache = LayoutCache::default();
    assert!(layout("aaa\n\nbbb\n\nccc\n\n- [ ] 任务\n", &mut cache).blocks.len() == 4);
    let hit = layout(after, &mut cache);
    // 挪了位置的块照旧命中原来的条目（缓存键不变，没有为了位置正确而重排它们）：
    // 只多出新插入的那一段。
    assert_eq!(cache.len(), 5, "4 个原有条目 + 新插入的一段");

    let cold = layout(after, &mut LayoutCache::default());
    for (i, (a, b)) in hit.blocks.iter().zip(&cold.blocks).enumerate() {
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "块 {i}：命中缓存的结果要与冷排版一致");
    }
    let parsed = parse_document(after, false);
    for (i, b) in hit.blocks.iter().enumerate() {
        assert_eq!(b.source_range, parsed.ranges[i], "块 {i} 的源区间");
        assert_eq!(b.start_line, parsed.start_lines[i], "块 {i} 的起始行号");
        assert_eq!(b.block_index, i);
    }
    let checkbox = hit.blocks[4].hits.iter().find_map(|h| match &h.kind {
        HitKind::Checkbox { source_byte, .. } => Some(*source_byte),
        _ => None,
    });
    assert_eq!(checkbox, Some(22), "复选框热区指向新位置的 `[`（原缓存里是 17）");

}

#[test]
fn identical_blocks_do_not_share_their_block_index() {
    let md = "# 同名\n\n正文\n\n# 同名\n\n结尾\n";
    let hit = warm(md, md);
    assert_eq!(hit.blocks[0].block_hash, hit.blocks[2].block_hash, "两个标题内容相同，共用一条缓存");
    for (i, b) in hit.blocks.iter().enumerate() {
        for h in &b.hits {
            if let HitKind::HeadingFold(bi) = h.kind {
                assert_eq!(bi, i, "折叠热区要指向自己这一块");
            }
        }
    }
}

#[test]
fn removing_text_above_shifts_positions_back() {
    let after = "bbb\n\nccc\n";
    let hit = warm("删掉的一段\n\nbbb\n\nccc\n", after);
    let cold = layout(after, &mut LayoutCache::default());
    assert!(same(&hit.blocks, &cold.blocks));
    assert_eq!(hit.blocks[0].source_range, 0..4);
    assert_eq!(hit.blocks[1].start_line, 2);
}
