//! GPUI 文字度量适配：把排版引擎的 `TextMeasurer` 接到 `Window::text_system`，
//! 并定义排版字体角色到 GPUI 字体的映射。

use gpui_kit::{Font, FontStyle, FontWeight, SharedString, TextRun, Window, font, px};
use mp_typeset::{FontRole, TextMeasurer};

pub fn role_to_font(role: FontRole, ui_family: &str, mono_family: &str) -> Font {
    let mut f = match role {
        FontRole::Mono => font(SharedString::from(mono_family.to_string())),
        _ => font(SharedString::from(ui_family.to_string())),
    };
    match role {
        FontRole::ProseBold => f.weight = FontWeight::BOLD,
        FontRole::ProseItalic | FontRole::Math => f.style = FontStyle::Italic,
        FontRole::ProseBoldItalic => {
            f.weight = FontWeight::BOLD;
            f.style = FontStyle::Italic;
        }
        FontRole::Prose | FontRole::Mono => {}
    }
    f
}

/// 基于 GPUI `Window::text_system` 的精确文字宽度度量和行高回调。
pub struct GpuiMeasurer<'a> {
    pub window: &'a Window,
    pub ui_family: String,
    pub mono_family: String,
}

impl TextMeasurer for GpuiMeasurer<'_> {
    fn measure_width(&mut self, text: &str, role: FontRole, size: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let clean = if text.contains('\n') {
            text.replace('\n', " ")
        } else {
            text.to_string()
        };
        let f = role_to_font(role, &self.ui_family, &self.mono_family);
        let run = TextRun {
            len: clean.len(),
            font: f,
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = self
            .window
            .text_system()
            .shape_line(SharedString::from(clean), px(size), &[run], None);
        shaped.width().into()
    }

    fn line_height(&mut self, role: FontRole, size: f32) -> f32 {
        let factor = match role {
            FontRole::Mono => 1.48,
            _ => 1.62,
        };
        (size * factor).round().max(size + 6.0)
    }
}
