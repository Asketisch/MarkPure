//! 纯 Rust TeX 数学公式排版入口。

pub mod constructs;
pub mod layout;
pub mod parse;
pub mod symbols;

use crate::items::{DisplayItem, TextMeasurer};
use mt_core::theme::RgbaColor;

/// 以 `(0.0, baseline = 0.0)` 为原点的公式排版盒。
#[derive(Debug, Clone)]
pub struct MathBox {
    pub width: f32,
    pub asc: f32,
    pub desc: f32,
    pub items: Vec<DisplayItem>,
}

/// 解析 TeX 表达式并生成渲染无关的排版绘制命令。
pub fn typeset_math(
    tex: &str,
    font_size: f32,
    display_mode: bool,
    color: RgbaColor,
    measurer: &mut dyn TextMeasurer,
) -> MathBox {
    let ast = parse::parse_tex(tex);
    layout::layout_node(&ast, font_size, display_mode, color, measurer)
}
