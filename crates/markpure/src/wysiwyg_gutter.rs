//! 所见即所得画布的行号栏：把可见块的锚点归并成源码行号，画在内容列左侧。
//!
//! 行号是源码行号（与状态栏 `Ln`、源码模式同一套），随内容滚动；空行与纯语法行
//! 在排版里没有自己的行，行号在此跳号。

use crate::theme_bridge::rgba_to_hsla;
use crate::wysiwyg_canvas::pf;
use gpui_kit::{App, Bounds, Pixels, SharedString, TextAlign, TextRun, Window, font, point, px};
use mp_typeset::{LaidDocument, LayoutRect, block_gutter_entries};
use mt_core::theme::ResolvedTheme;
use std::ops::Range;

/// 行号栏占用的宽度（含与内容列的间距）。
pub const GUTTER_WIDTH: f32 = 56.0;
/// 行号右缘到内容列左缘的距离：给标题折叠箭头（内容左侧 4–24px）让位。
const GAP_TO_CONTENT: f32 = 30.0;
/// 行号字号相对正文字号的比例。
const NUMBER_SCALE: f32 = 0.8;

/// 一帧里画出的一个行号：源码行号、屏幕矩形、是否为光标所在行。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GutterNumber {
    pub line: usize,
    pub screen_rect: LayoutRect,
    pub active: bool,
}

/// 行号栏的字体：界面字体族 + 正文字号（行号按比例缩小）。
#[derive(Debug, Clone, Copy)]
pub struct GutterFont<'a> {
    pub family: &'a str,
    pub base_size: f32,
}

/// 绘制可见范围内的行号并返回它们。预览与关闭行号时调用方不传字体，不进这里。
#[allow(clippy::too_many_arguments)]
pub fn paint_line_numbers(
    laid: &LaidDocument,
    visible: Range<usize>,
    bounds: Bounds<Pixels>,
    scroll_y: f32,
    line_of_byte: &dyn Fn(usize) -> usize,
    active_line: usize,
    font_spec: &GutterFont<'_>,
    theme: &ResolvedTheme,
    window: &mut Window,
    cx: &mut App,
) -> Vec<GutterNumber> {
    let size = (font_spec.base_size * NUMBER_SCALE).max(9.5);
    let face = font(SharedString::from(font_spec.family.to_string()));
    let right = pf(bounds.origin.x) + laid.content_left - GAP_TO_CONTENT;
    let origin_y = pf(bounds.origin.y) - scroll_y;
    let view_h = pf(bounds.size.height);
    let idle = rgba_to_hsla(theme.text_secondary.with_alpha(0.8));
    let current = rgba_to_hsla(theme.text);
    let mut out = Vec::new();
    let mut min_line = 0;

    for bi in visible {
        let block = &laid.blocks[bi];
        if block.shed {
            continue;
        }
        let top = origin_y + laid.tops[bi];
        if top + block.height < -8.0 || top > view_h + 8.0 {
            continue;
        }
        for e in block_gutter_entries(block, line_of_byte, min_line) {
            min_line = e.line;
            let y = top + e.y;
            if y + e.h < 0.0 || y > view_h {
                continue;
            }
            let text = e.line.to_string();
            let active = e.line == active_line;
            let run = TextRun {
                len: text.len(),
                font: face.clone(),
                color: if active { current } else { idle },
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(SharedString::from(text), px(size), &[run], None);
            let w = pf(shaped.width());
            // 右对齐到栏的右缘；用与正文相同的行盒高度绘制，由文本系统垂直居中。
            let origin = point(px(right - w), px(y));
            let _ = shaped.paint(origin, px(e.h), TextAlign::Left, None, window, cx);
            out.push(GutterNumber { line: e.line, screen_rect: LayoutRect::new(right - w, y, w, e.h), active });
        }
    }
    out
}
