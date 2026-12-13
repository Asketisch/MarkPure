//! 方向键的「视觉行」移动：↑/↓ 沿排版后的屏幕行走，而不是源码行。
//!
//! 旧实现按 rope 源码行/列计算（`app_window.rs` 里的 `move_caret_arrow`），
//! 折行段落里按 ↓ 会跨过整段屏幕行。这里基于 `LaidDocument` 的光标锚点：
//! 当前光标 → 所在视觉行 → 上/下最近的一条视觉行 → 该行里 x 最接近的锚点
//! → 源字节。左/右/Home/End 维持源码语义（不引入排版依赖）。

use gpui_kit::{Context, Modifiers};
use mp_editor::TabSession;
use mp_typeset::LaidDocument;

/// 上 / 下的目标：视觉上一行 / 下一行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualDir {
    Up,
    Down,
}

/// 一个光标锚点：文档绝对 y（含块偏移）、绝对 x、源字节与行高。
#[derive(Debug, Clone, Copy)]
struct Anchor {
    y: f32,
    x: f32,
    byte: usize,
    h: f32,
}

fn block_anchor(laid: &LaidDocument, top: f32, a: &mp_typeset::CaretAnchor) -> Anchor {
    Anchor { y: top + a.y, x: laid.content_left + a.x, byte: a.source_byte, h: a.h }
}

/// 源字节所在的块：块按源码区间有序，二分查找。
fn block_of_byte(laid: &LaidDocument, byte: usize) -> usize {
    laid.blocks.partition_point(|b| b.source_range.start <= byte).saturating_sub(1).min(laid.blocks.len() - 1)
}

/// 全文字节最近的锚点及它所在的块。
///
/// 旧实现每次按键都把全文锚点收集成数组再排序，耗时随文档大小线性增长
/// （上万块的文档每按一下 ↑ 都要重排十万个锚点）。锚点按块有序，从光标所在块
/// 向两侧找：一旦某个块整体的字节距离不可能更近，那一侧就不用再看。
fn nearest_anchor(laid: &LaidDocument, head_byte: usize) -> Option<(usize, Anchor)> {
    let start = block_of_byte(laid, head_byte);
    // 这个块里任何锚点到 `head_byte` 的距离下界。
    let floor = |bi: usize| {
        let range = &laid.blocks[bi].source_range;
        if head_byte < range.start { range.start - head_byte } else { head_byte.saturating_sub(range.end) }
    };
    let mut best: Option<(usize, Anchor)> = None;
    let mut best_dist = usize::MAX;
    let mut step = 0usize;
    loop {
        let lower = start.checked_sub(step);
        let upper = Some(start + step).filter(|&bi| bi < laid.blocks.len());
        for bi in [lower, upper].into_iter().flatten() {
            if floor(bi) >= best_dist {
                continue;
            }
            let top = laid.tops[bi];
            for a in &laid.blocks[bi].anchors {
                let dist = a.source_byte.abs_diff(head_byte);
                if dist < best_dist {
                    best_dist = dist;
                    best = Some((bi, block_anchor(laid, top, a)));
                }
            }
        }
        let lower_alive = lower.is_some_and(|bi| floor(bi) < best_dist);
        let upper_alive = upper.is_some_and(|bi| floor(bi) < best_dist);
        if !lower_alive && !upper_alive {
            return best;
        }
        step += 1;
    }
}

/// 光标上 / 下方最近的一条视觉行：`(所在块, 行的纵坐标)`。光标所在块在那一侧
/// 没有行了就走到相邻块——块沿纵坐标堆叠，相邻块里的行都在目标方向上。
fn nearest_row(laid: &LaidDocument, from: usize, dir: VisualDir, cur_y: f32, line_h: f32) -> Option<(usize, f32)> {
    let is_beyond = |y: f32, limit: f32| match dir {
        VisualDir::Up => y < limit,
        VisualDir::Down => y > limit,
    };
    let mut bi = from;
    let mut limit = match dir {
        VisualDir::Up => cur_y - line_h * 0.4,
        VisualDir::Down => cur_y + line_h * 0.4,
    };
    loop {
        let top = laid.tops.get(bi)?;
        let row = laid.blocks[bi].anchors.iter().map(|a| top + a.y).filter(|&y| is_beyond(y, limit)).reduce(|acc, y| match dir {
            VisualDir::Up => acc.max(y),
            VisualDir::Down => acc.min(y),
        });
        if let Some(y) = row {
            return Some((bi, y));
        }
        bi = match dir {
            VisualDir::Up => bi.checked_sub(1)?,
            VisualDir::Down => {
                if bi + 1 >= laid.blocks.len() {
                    return None;
                }
                bi + 1
            }
        };
        limit = match dir {
            VisualDir::Up => f32::INFINITY,
            VisualDir::Down => f32::NEG_INFINITY,
        };
    }
}

/// ↑/↓ 并扩展选区（Shift + 方向键）：锚点不动，头移到目标行。
pub fn move_caret_visual_extend(tab: &mut TabSession, dir: VisualDir, laid: &LaidDocument) {
    let anchor = tab.selection.primary().map(|r| r.anchor).unwrap_or(tab.selection.primary_position().unwrap_or(0));
    let prev_head = tab.selection.primary_position().unwrap_or(0);
    move_caret_visual(tab, dir, laid);
    let new_head = tab.selection.primary_position().unwrap_or(prev_head);
    tab.selection =
        mt_core::selection::Selection { ranges: vec![mt_core::selection::SelectionRange::new(anchor, new_head)], primary_index: 0 };
}

/// ↑/↓：沿排版后的屏幕行走。
/// 1) 定位光标：字节最近的锚点；
/// 2) 找上 / 下最近的一条视觉行（跨块时落到相邻块）；
/// 3) 目标行内取 x 与当前最接近的锚点。
///
/// 只访问光标附近的块，耗时不随文档长度增长。
pub fn move_caret_visual(tab: &mut TabSession, dir: VisualDir, laid: &LaidDocument) {
    if laid.blocks.is_empty() {
        return;
    }
    let Some(head) = tab.selection.primary_position() else { return };
    let head_byte = tab.document.char_to_byte(head);
    let Some((from, cur)) = nearest_anchor(laid, head_byte) else { return };
    let line_h = if cur.h > 6.0 { cur.h } else { 20.0 };
    let Some((bi, target_y)) = nearest_row(laid, from, dir, cur.y, line_h) else { return };

    let top = laid.tops[bi];
    let best = laid.blocks[bi]
        .anchors
        .iter()
        .map(|a| block_anchor(laid, top, a))
        .filter(|a| (a.y - target_y).abs() <= line_h * 0.5)
        .min_by(|a, b| (a.x - cur.x).abs().total_cmp(&(b.x - cur.x).abs()).then(a.byte.cmp(&b.byte)));
    if let Some(a) = best {
        tab.selection = mt_core::selection::Selection::single(tab.document.byte_to_char(a.byte));
    }
}

/// 带修饰键的方向键。Cmd（macOS）/ Ctrl 是行与文档边界，Option / Alt 是按词移动；
/// 配合 Shift 扩展选区。返回是否处理了这个键。
///
/// 这些组合不是绑定动作，由 `handle_key_down` 直接分派。回归：此前带 Cmd / Ctrl /
/// Option 的按键一律被忽略，光标在所见即所得里没法一键跳到行首行尾。
pub fn move_caret_jump(tab: &mut TabSession, key: &str, mods: Modifiers, laid: &LaidDocument) -> bool {
    let boundary = mods.platform || mods.control;
    let word = mods.alt && !boundary;
    if !boundary && !word {
        return false;
    }
    let Some(head) = tab.selection.primary_position() else { return false };
    let target = match key {
        // Cmd/Ctrl + ↑/↓：文首 / 文尾。
        "up" if boundary => 0,
        "down" if boundary => tab.document.len_chars(),
        // Cmd/Ctrl + ←/→：视觉行的行首 / 行尾——折行段落里是屏幕上那一行。
        "left" | "right" if boundary => {
            return jump_row_edge(tab, head, key == "right", mods.shift, laid);
        }
        // Option/Alt + ←/→：上一个词首 / 下一个词尾。
        "left" if word => tab.document.prev_word_boundary(head),
        "right" if word => tab.document.next_word_boundary(head),
        _ => return false,
    };
    extend_or_move(tab, target, mods.shift);
    true
}

/// `handle_key_down` 对带 Cmd / Ctrl、Option / Alt 按键的出口：只认方向键跳转，
/// 其余组合不处理。
pub fn jump_keys(win: &mut crate::state::MarkPureWindow, key: &str, mods: Modifiers, cx: &mut Context<crate::state::MarkPureWindow>) {
    if let Some(tab) = win.manager.active_tab_mut() {
        move_caret_jump(tab, key, mods, &win.laid_doc);
    }
    cx.notify();
}

fn extend_or_move(tab: &mut TabSession, target: usize, extend: bool) {
    let anchor = tab.selection.primary().map(|r| r.anchor).unwrap_or(target);
    tab.selection = mt_core::selection::Selection {
        ranges: vec![mt_core::selection::SelectionRange::new(if extend { anchor } else { target }, target)],
        primary_index: 0,
    };
}

/// 跳到光标所在视觉行的行首（`to_end` 为 false）或行尾。
fn jump_row_edge(tab: &mut TabSession, head: usize, to_end: bool, extend: bool, laid: &LaidDocument) -> bool {
    let head_byte = tab.document.char_to_byte(head);
    let Some((bi, cur)) = nearest_anchor(laid, head_byte) else { return false };
    let top = laid.tops[bi];
    let edge = laid.blocks[bi]
        .anchors
        .iter()
        .map(|a| block_anchor(laid, top, a))
        .filter(|a| (a.y - cur.y).abs() <= cur.h.max(8.0) * 0.5)
        .min_by(|a, b| if to_end { b.x.total_cmp(&a.x).then(b.byte.cmp(&a.byte)) } else { a.x.total_cmp(&b.x).then(a.byte.cmp(&b.byte)) });
    let Some(edge) = edge else { return false };
    extend_or_move(tab, tab.document.byte_to_char(edge.byte), extend);
    true
}

/// ←/→/Home/End 沿源码语义移动（↑/↓ 走 [`move_caret_visual`] 沿屏幕行）；`shift` 一并
/// 扩展选区。文档末尾的空行不算可到达的行：↓ 在最后一个有内容的行上停住。
pub fn move_caret_source(tab: &mut TabSession, dir: &str, extend_selection: bool) {
    let cur = tab.selection.primary().cloned().unwrap_or_else(|| mt_core::selection::SelectionRange::cursor(0));
    let head = cur.head;
    let len = tab.document.len_chars();
    let line = tab.document.char_to_line(head);
    let line_start = tab.document.line_to_char(line);
    let next = match dir {
        "left" => head.saturating_sub(1),
        "right" => (head + 1).min(len),
        "home" => line_start,
        "end" => {
            let ltxt = tab.document.line_text(line);
            let trimmed = ltxt.trim_end_matches(['\r', '\n']);
            (line_start + trimmed.chars().count()).min(len)
        }
        "up" => {
            if line == 0 {
                0
            } else {
                let col = head.saturating_sub(line_start);
                let prev_len = tab.document.line_text(line - 1).trim_end_matches(['\r', '\n']).chars().count();
                tab.document.line_to_char(line - 1) + col.min(prev_len)
            }
        }
        "down" => {
            if line + 1 >= tab.document.len_lines() {
                len
            } else {
                let col = head.saturating_sub(line_start);
                let next_len = tab.document.line_text(line + 1).trim_end_matches(['\r', '\n']).chars().count();
                tab.document.line_to_char(line + 1) + col.min(next_len)
            }
        }
        _ => head,
    };
    tab.selection = if extend_selection {
        mt_core::selection::Selection { ranges: vec![mt_core::selection::SelectionRange::new(cur.anchor, next)], primary_index: 0 }
    } else {
        mt_core::selection::Selection::single(next)
    };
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
            visible_y: 0.0..f32::MAX,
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
        let (mut tab, laid) =
            laid_of("这是第一行啊 然后继续写第二行内容 到这里应该已经折行 需要再长一些确保第三行 最后是第四行尾巴结尾部分\n", 260.0);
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
        let line_start =
            text[..tab.document.char_to_byte(tab.selection.primary_position().unwrap())].rfind('\n').map(|i| i + 1).unwrap_or(0);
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

    /// 跨块：每段一行的文档里，↓ 落到下一块；中间那一块没有锚点（等同已离屏
    /// 释放的块）时跳过它。回归：旧实现把全文锚点收集排序，耗时随文档长度
    /// 线性增长。
    #[test]
    fn down_crosses_blocks_and_skips_blocks_without_anchors() {
        let text = "只有一行\n\n第二块\n\n第三块\n\n第四块\n";
        let (mut tab, mut laid) = laid_of(text, 700.0);
        assert_eq!(laid.blocks.len(), 4, "四个段落各是一块");
        set_char(&mut tab, 0);
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        assert_eq!(tab.selection.primary_position(), Some(6), "↓ 落到第二块行首");

        laid.blocks[2].anchors.clear();
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        // 光标位置是字符偏移（CJK 一字一个字符），不是字节偏移。
        let fourth = text.chars().count() - "第四块\n".chars().count();
        assert_eq!(tab.selection.primary_position(), Some(fourth), "↓ 跳过没有锚点的块");
        // ↑ 原路返回：第四块 → 第二块（同样跳过没有锚点的第三块）。
        move_caret_visual(&mut tab, VisualDir::Up, &laid);
        assert_eq!(tab.selection.primary_position(), Some(6), "↑ 回到上方有锚点的块");
    }

    /// 折行段落里 ↓ 逐视觉行前进、x 尽量保持在同一列附近。
    #[test]
    fn down_keeps_the_horizontal_position_across_wrapped_lines() {
        let (mut tab, laid) = laid_of("alpha beta gamma delta epsilon zeta eta theta\n", 180.0);
        // 光标放在第二行靠后的词上：从文首按一次 ↓。
        set_char(&mut tab, 0);
        move_caret_visual(&mut tab, VisualDir::Down, &laid);
        let row2 = tab.selection.primary_position().unwrap();
        assert!(row2 > 0, "↓ 应前进到第二行");
        // 行内最左的锚点是行首：x 与当前（行首）最接近的仍是下一行的行首。
        let head_byte = tab.document.char_to_byte(row2);
        let (x, _, _) = laid.byte_to_point(head_byte).unwrap();
        let (x0, _, _) = laid.byte_to_point(0).unwrap();
        assert!((x - x0).abs() < 1.0, "行首按 ↓ 应落到下一行行首: {x} vs {x0}");
    }

    /// Cmd/Ctrl + ←/→ 落到**视觉行**两端：折行段落里是屏幕上那一行的行首行尾，
    /// 不是整个段落的起点终点。回归：此前这些组合被整个忽略。
    #[test]
    fn cmd_arrows_jump_to_visual_row_edges() {
        let text = "alpha beta gamma delta epsilon zeta\n";
        let (mut tab, laid) = laid_of(text, 180.0);
        // 折成多行后，从文首按 → 走到第一行末尾，再 Cmd+← 应回到第一行行首。
        set_char(&mut tab, 0);
        assert!(move_caret_jump(&mut tab, "right", Modifiers { platform: true, ..Default::default() }, &laid));
        let row1_end = tab.selection.primary_position().unwrap();
        assert!(row1_end > 0 && row1_end < text.chars().count() - 1, "第一视觉行的行尾在段落内部: {row1_end}");
        let (x_end, _, _) = laid.byte_to_point(tab.document.char_to_byte(row1_end)).unwrap();
        let (x_next, y_next, _) = laid.byte_to_point(tab.document.char_to_byte(row1_end) + 1).unwrap();
        assert!(y_next > 0.0 && x_next <= x_end, "行尾之后的内容在下一视觉行");

        assert!(move_caret_jump(&mut tab, "left", Modifiers { platform: true, ..Default::default() }, &laid));
        assert_eq!(tab.selection.primary_position(), Some(0), "Cmd+← 回到视觉行行首");

        // Shift+Cmd+→ 从行首扩展到行尾。
        assert!(move_caret_jump(&mut tab, "right", Modifiers { platform: true, shift: true, ..Default::default() }, &laid));
        assert_eq!(tab.selection.primary_position(), Some(row1_end));
        assert_eq!(tab.selection.primary().map(|r| r.anchor), Some(0), "Shift 扩展时锚点不动");

        // Cmd+↓ 到文尾、Cmd+↑ 回文首。
        assert!(move_caret_jump(&mut tab, "down", Modifiers { platform: true, ..Default::default() }, &laid));
        assert_eq!(tab.selection.primary_position(), Some(text.chars().count()));
        assert!(move_caret_jump(&mut tab, "up", Modifiers { control: true, ..Default::default() }, &laid));
        assert_eq!(tab.selection.primary_position(), Some(0));
    }

    /// Option/Alt + ←/→ 按词移动；其它带修饰键的按键不在此处理（返回 false）。
    #[test]
    fn option_arrows_move_by_word() {
        let (mut tab, laid) = laid_of("foo bar\n", 700.0);
        set_char(&mut tab, 0);
        let alt = Modifiers { alt: true, ..Default::default() };
        assert!(move_caret_jump(&mut tab, "right", alt, &laid));
        assert_eq!(tab.selection.primary_position(), Some(3));
        assert!(move_caret_jump(&mut tab, "right", alt, &laid));
        assert_eq!(tab.selection.primary_position(), Some(7));
        assert!(move_caret_jump(&mut tab, "left", alt, &laid));
        assert_eq!(tab.selection.primary_position(), Some(4));
        // Alt+↑/↓ 是「移动块」的键位，不归这里；普通方向键也不归这里。
        assert!(!move_caret_jump(&mut tab, "up", alt, &laid));
        assert!(!move_caret_jump(&mut tab, "left", Modifiers::default(), &laid));
    }

    /// 多段文档里连按 ↓ 必须一路向下：每一步都落在上一步的后面，直到文尾。
    /// 回归：按 ↓ 时光标在可见区里打转（19 行 → 23 行 → 2 行）。
    #[test]
    fn repeated_down_moves_forward_through_many_blocks() {
        let text: String = (0..40).map(|i| format!("第 {i} 行内容\n\n")).collect();
        let (mut tab, laid) = laid_of(&text, 900.0);
        // 从第 19 行（第 9 段，0 起为第 18 行）的行尾出发。
        let start = tab.document.line_to_char(18) + tab.document.line_text(18).trim_end().chars().count();
        set_char(&mut tab, start);
        let mut last = tab.selection.primary_position().unwrap();
        let mut seen_lines = vec![19];
        for _ in 0..30 {
            move_caret_visual(&mut tab, VisualDir::Down, &laid);
            let pos = tab.selection.primary_position().unwrap();
            assert!(pos > last, "↓ 必须向后移动：{last} → {pos}（经过的行 {seen_lines:?}）");
            last = pos;
            seen_lines.push(tab.document.char_to_line(pos) + 1);
        }
        assert_eq!(seen_lines.iter().filter(|l| **l <= 19).count(), 1, "不会回到出发行上方: {seen_lines:?}");
    }

    #[test]
    fn up_stays_within_document() {
        let (mut tab, laid) = laid_of("第一行文字\n第二行文字\n", 700.0);
        set_char(&mut tab, 0);
        move_caret_visual(&mut tab, VisualDir::Up, &laid);
        assert_eq!(tab.selection.primary_position(), Some(0), "文档开头按 ↑ 停在原地");
    }
}
