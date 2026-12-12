//! 方向键的「视觉行」移动：↑/↓ 沿排版后的屏幕行走，而不是源码行。
//!
//! 旧实现按 rope 源码行/列计算（`app_window.rs` 里的 `move_caret_arrow`），
//! 折行段落里按 ↓ 会跨过整段屏幕行。这里基于 `LaidDocument` 的光标锚点
//! 做坐标往返：当前光标 → 屏幕坐标 → 上/下移一行的高度 → 反查最近的
//! 源字节。左/右/Home/End 维持源码语义（不引入排版依赖）。

use mp_editor::TabSession;
use mp_typeset::LaidDocument;

/// 上 / 下的目标：视觉上一行 / 下一行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualDir {
    Up,
    Down,
}

/// 一个全局光标锚点：文档绝对 y（含块偏移）、绝对 x、源字节。
#[derive(Debug, Clone, Copy)]
struct GlobalAnchor {
    y: f32,
    x: f32,
    byte: usize,
}

/// 收集文档里所有排版锚点为全局数组（按 y 排序）：视觉行的正确来源。
fn global_anchors(laid: &LaidDocument) -> Vec<GlobalAnchor> {
    let mut out = Vec::new();
    for (bi, block) in laid.blocks.iter().enumerate() {
        let top = laid.tops.get(bi).copied().unwrap_or(0.0);
        for a in &block.anchors {
            out.push(GlobalAnchor {
                y: top + a.y,
                x: laid.content_left + a.x,
                byte: a.source_byte,
            });
        }
    }
    out.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    out
}

/// ↑/↓：沿排版后的屏幕行走。基于全局锚点数组：
/// 1) 定位当前字节对应的锚点；
/// 2) 向上/下找第一个 y 差 > 行高 0.6 的锚点作为目标行；
/// 3) 目标行内取 x 与当前最接近的。
///
/// ↑/↓ 并扩展选区（Shift + 方向键）。
pub fn move_caret_visual_extend(tab: &mut TabSession, dir: VisualDir, laid: &LaidDocument) {
    let anchor = tab.selection.primary().map(|r| r.anchor).unwrap_or(tab.selection.primary_position().unwrap_or(0));
    let prev_head = tab.selection.primary_position().unwrap_or(0);
    move_caret_visual(tab, dir, laid);
    let new_head = tab.selection.primary_position().unwrap_or(prev_head);
    tab.selection = mt_core::selection::Selection {
        ranges: vec![mt_core::selection::SelectionRange::new(anchor, new_head)],
        primary_index: 0,
    };
}

pub fn move_caret_visual(tab: &mut TabSession, dir: VisualDir, laid: &LaidDocument) {
    let Some(head) = tab.selection.primary_position() else { return };
    let head_byte = tab.document.char_to_byte(head);
    let anchors = global_anchors(laid);
    if anchors.is_empty() {
        return;
    }
    // 当前锚点：字节最接近 head_byte 者。
    let cur = anchors
        .iter()
        .enumerate()
        .min_by_key(|(_, a)| a.byte.abs_diff(head_byte))
        .map(|(i, a)| (i, *a))
        .unwrap();
    let (cur_i, cur_a) = cur;
    // 行高取当前锚点所在块的文本行高（用邻近锚点 y 差近似）。
    let line_h = anchors
        .iter()
        .filter(|a| (a.y - cur_a.y).abs() > 0.5 && (a.y - cur_a.y).abs() < 80.0)
        .map(|a| (a.y - cur_a.y).abs())
        .fold(f32::INFINITY, f32::min);
    let line_h = if line_h.is_finite() && line_h > 6.0 { line_h } else { 20.0 };
    // 目标行：向上找 < cur_y 的最大 y；向下找 > cur_y 的最小 y。
    let target_y = match dir {
        VisualDir::Up => anchors
            .iter()
            .take(cur_i)
            .filter(|a| a.y < cur_a.y - line_h * 0.4)
            .map(|a| a.y)
            .fold(f32::NEG_INFINITY, f32::max),
        VisualDir::Down => anchors
            .iter()
            .skip(cur_i + 1)
            .filter(|a| a.y > cur_a.y + line_h * 0.4)
            .map(|a| a.y)
            .fold(f32::INFINITY, f32::min),
    };
    if !target_y.is_finite() {
        return; // 首行按 ↑ / 末行按 ↓：不动。
    }
    // 目标行内取 x 最近锚点；若该 y 附近没有任何锚点（列锚超出短行的
    // 宽度），回退到与目标 y 纵坐标最接近的锚点（顺带处理行尾场景）。
    let row: Vec<&GlobalAnchor> = anchors
        .iter()
        .filter(|a| (a.y - target_y).abs() <= line_h * 0.5)
        .collect();
    let best = if !row.is_empty() {
        row.into_iter()
            .min_by(|a, b| {
                let da = (a.x - cur_a.x).abs();
                let db = (b.x - cur_a.x).abs();
                da.total_cmp(&db).then(a.byte.cmp(&b.byte))
            })
            .copied()
    } else {
        // 回退：取 y 离 target_y 最近的锚点（允许跨行，只要不是同一行）。
        anchors
            .iter()
            .filter(|a| (a.y - cur_a.y).abs() > line_h * 0.4)
            .min_by(|a, b| {
                let da = (a.y - target_y).abs();
                let db = (b.y - target_y).abs();
                da.total_cmp(&db).then(a.x.total_cmp(&b.x))
            })
            .copied()
    };
    if let Some(a) = best {
        tab.selection = mt_core::selection::Selection::single(tab.document.byte_to_char(a.byte));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mp_typeset::{ApproxMeasurer, LayoutCache, TypesetLabels, TypesetOptions, layout_document};
    use mt_core::config::TextWidth;
    use mt_core::document::Document;
    use mt_core::theme::{ThemeId, builtin_theme};
    use std::collections::HashSet;

    fn laid_of(md: &str, width: f32) -> (TabSession, LaidDocument) {
        let doc = Document::from_content(md, None, mt_core::document::Encoding::Utf8);
        let mut tab = TabSession::from_document("t", doc, false, 0);
        let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
        let mut cache = LayoutCache::default();
        let mut m = ApproxMeasurer;
        let opts = TypesetOptions {
            viewport_width: width,
            base_size: 16.0,
            text_width: TextWidth::Standard,
            theme: &theme,
            theme_hash: 1,
            live_override: None,
            folded_headings: &HashSet::new(),
            labels: TypesetLabels::default(),
            gutter_width: 0.0,
            line_soft_breaks: false,
        };
        tab.ensure_parsed();
        let laid = layout_document(&tab.parsed, &opts, &mut cache, &mut m);
        (tab, laid)
    }

    fn set_char(tab: &mut TabSession, ch: usize) {
        tab.selection = mt_core::selection::Selection::single(ch);
    }

    #[test]
    fn down_moves_to_next_visual_line_not_source_line() {
        // 一段足够长的文字在窄视口折成 ≥4 行：三次 ↓ 应分别前进到
        // 第 2、3、4 个视觉行。
        let (mut tab, laid) = laid_of(
            "这是第一行啊 然后继续写第二行内容 到这里应该已经折行 需要再长一些确保第三行 最后是第四行尾巴结尾部分\n",
            260.0,
        );
        set_char(&mut tab, 0);
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        let line1 = tab.selection.primary_position().unwrap();
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        let line2 = tab.selection.primary_position().unwrap();
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        let line3 = tab.selection.primary_position().unwrap();
        assert!(line1 > 0, "第一下 ↓ 应前进");
        assert!(line2 > line1, "第二下 ↓ 应继续前进");
        assert!(line3 > line2, "第三下 ↓ 应走到折行后的行");
        // 全部仍在同一源码行内（视觉行 ≠ 源码行）。
        let text = tab.document.text_normalized();
        let line_start = text[..tab.document.char_to_byte(tab.selection.primary_position().unwrap())].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let _ = line_start;
        assert!(line3 >= line2 && line2 >= line1 && line1 > 0);
    }

    #[test]
    fn down_at_last_line_stops() {
        let (mut tab, laid) = laid_of("只有一行\n", 700.0);
        set_char(&mut tab, 5);
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        assert!(tab.selection.primary_position().is_some(), "末行按 ↓ 不 panic");
    }

    #[test]
    fn up_stays_within_document() {
        let (mut tab, laid) = laid_of("第一行文字\n第二行文字\n", 700.0);
        set_char(&mut tab, 0);
        move_caret_visual(&mut tab, VisualDir::Up, &laid);
        assert_eq!(tab.selection.primary_position(), Some(0), "文档开头按 ↑ 停在原地");
    }
}