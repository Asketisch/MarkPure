//! 大纲的可见窗口：长文档可能有上千个标题，面板只排版滚动位置附近的那些行。
//!
//! 面板里一个标题占一行、行高固定，所以第 `k` 行的纵坐标是 `k * OUTLINE_ROW_PITCH`；
//! 窗口外的行用一个等高的占位块代替，滚动条的总长度不变。

use std::ops::Range;

/// 大纲一行的高度（像素）。留白算在行高里，行与行之间不再加间隙。
pub const OUTLINE_ROW_PITCH: f32 = 30.0;
/// 条数不超过它时整列排版：短大纲的行为与窗口化之前完全一致。
pub const OUTLINE_WINDOW_MIN: usize = 90;
/// 视口外上下各多排版的行数：快速滚动时不至于先露出空白。
const OVERSCAN: usize = 12;
/// 视口高度的估算行数。取值远大于任何现实的检视面板高度；宁可多排几行，
/// 也不能漏排。
const ASSUMED_VIEW_ROWS: usize = 80;

/// 需要排版的行下标（相对完整列表）。`scroll_top` 是面板当前的滚动位置（像素）。
pub fn visible_window(total: usize, scroll_top: f32) -> Range<usize> {
    if total <= OUTLINE_WINDOW_MIN {
        return 0..total;
    }
    let first_row = ((scroll_top.max(0.0) / OUTLINE_ROW_PITCH) as usize).min(total);
    let first = first_row.saturating_sub(OVERSCAN);
    let last = first_row.saturating_add(ASSUMED_VIEW_ROWS + OVERSCAN).min(total);
    first..last.max(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 短大纲整列排版，不引入占位块。
    #[test]
    fn short_outlines_are_rendered_whole() {
        assert_eq!(visible_window(0, 0.0), 0..0);
        assert_eq!(visible_window(OUTLINE_WINDOW_MIN, 0.0), 0..OUTLINE_WINDOW_MIN);
        assert_eq!(visible_window(OUTLINE_WINDOW_MIN, 10_000.0), 0..OUTLINE_WINDOW_MIN);
    }

    /// 长大纲只排版滚动位置附近的行：从顶部看是开头一段，滚到中间时窗口跟着走。
    #[test]
    fn long_outlines_render_only_rows_near_the_scroll_position() {
        let total = 1_300;
        let top = visible_window(total, 0.0);
        assert_eq!(top, 0..80 + OVERSCAN);

        // 滚过 600 行：窗口从 588 行开始，到视口估算的末尾再加余量。
        let scrolled = visible_window(total, 600.0 * OUTLINE_ROW_PITCH);
        assert_eq!(scrolled, 600 - OVERSCAN..600 + ASSUMED_VIEW_ROWS + OVERSCAN);

        // 滚到底：窗口停在最后一行，不会越界。
        let bottom = visible_window(total, 1_000_000.0);
        assert_eq!(bottom, total - OVERSCAN..total);
    }

    /// 滚动位置为负或非有限值（布局尚未稳定的瞬间）时退化为安全的窗口，不 panic。
    #[test]
    fn odd_scroll_positions_clamp_to_a_valid_window() {
        let total = 400;
        assert_eq!(visible_window(total, -50.0), 0..80 + OVERSCAN);
        assert_eq!(visible_window(total, f32::NAN), 0..80 + OVERSCAN);
        assert_eq!(visible_window(total, f32::INFINITY), total - OVERSCAN..total);
    }
}
