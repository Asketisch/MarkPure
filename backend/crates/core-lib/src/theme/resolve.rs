//! 将 CSS 颜色/字号字符串解析为强类型 RGBA 数值与排版比例，并支持提取旧版工作区 CSS 变量。

use super::ThemeColors;
use regex::Regex;

/// 归一化 RGBA 颜色（0..=255）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self { a, ..self }
    }

    pub fn to_u32_rgb(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub fn to_u32_rgba(self) -> u32 {
        ((self.r as u32) << 24)
            | ((self.g as u32) << 16)
            | ((self.b as u32) << 8)
            | (self.a as u32)
    }

    pub fn blend(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| ((a as f32) + (b as f32 - a as f32) * t).round() as u8;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    /// 解析 `#RGB`、`#RRGGBB`、`#RRGGBBAA`、`rgb(...)`、`rgba(...)`、`hsl(...)`、`hsla(...)`。
    pub fn parse_css(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if let Some(hex) = s.strip_prefix('#') {
            return parse_hex(hex);
        }
        let lower = s.to_ascii_lowercase();
        if let Some(inner) = lower.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
            return parse_rgb_fn(inner, true);
        }
        if let Some(inner) = lower.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
            return parse_rgb_fn(inner, false);
        }
        if let Some(inner) = lower.strip_prefix("hsla(").and_then(|v| v.strip_suffix(')')) {
            return parse_hsl_fn(inner, true);
        }
        if let Some(inner) = lower.strip_prefix("hsl(").and_then(|v| v.strip_suffix(')')) {
            return parse_hsl_fn(inner, false);
        }
        None
    }
}

fn parse_hex(hex: &str) -> Option<RgbaColor> {
    let bytes = hex.as_bytes();
    match bytes.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(RgbaColor::rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(RgbaColor::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(RgbaColor::new(r, g, b, a))
        }
        _ => None,
    }
}

fn parse_rgb_fn(inner: &str, has_alpha: bool) -> Option<RgbaColor> {
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if (has_alpha && parts.len() != 4) || (!has_alpha && parts.len() != 3) {
        return None;
    }
    let r = parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8;
    let g = parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8;
    let b = parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8;
    let a = if has_alpha {
        (parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        255
    };
    Some(RgbaColor::new(r, g, b, a))
}

fn parse_hsl_fn(inner: &str, has_alpha: bool) -> Option<RgbaColor> {
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if (has_alpha && parts.len() != 4) || (!has_alpha && parts.len() != 3) {
        return None;
    }
    let h = (parts[0].trim_end_matches("deg").parse::<f32>().ok()? % 360.0 + 360.0) % 360.0 / 360.0;
    let s = parts[1].trim_end_matches('%').parse::<f32>().ok()?.clamp(0.0, 100.0) / 100.0;
    let l = parts[2].trim_end_matches('%').parse::<f32>().ok()?.clamp(0.0, 100.0) / 100.0;
    let a = if has_alpha {
        (parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        255
    };
    let (r, g, b) = if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        (v, v, v)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let hue = |t: f32| -> u8 {
            let mut t = t;
            if t < 0.0 { t += 1.0; }
            if t > 1.0 { t -= 1.0; }
            let val = if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            };
            (val.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        (hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0))
    };
    Some(RgbaColor::new(r, g, b, a))
}

/// 供 `gpui` 界面与 `mp_typeset` 排版直接消费的强类型主题色板。
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTheme {
    pub is_dark: bool,
    pub bg: RgbaColor,
    pub bg_secondary: RgbaColor,
    pub bg_tab_active: RgbaColor,
    pub bg_tab_inactive: RgbaColor,
    pub text: RgbaColor,
    pub text_secondary: RgbaColor,
    pub accent: RgbaColor,
    pub accent_hover: RgbaColor,
    pub border: RgbaColor,
    pub menu_hover_bg: RgbaColor,
    pub menu_hover_text: RgbaColor,
    pub status_bg: RgbaColor,
    pub scrollbar_thumb: RgbaColor,
    pub highlight_bg: RgbaColor,
    pub cell_selected_bg: RgbaColor,
    pub heading_colors: [RgbaColor; 6],
    pub heading_scales: [f32; 6],
    pub code_bg: RgbaColor,
    pub code_block_bg: RgbaColor,
    pub link_color: RgbaColor,
    pub link_hover_color: RgbaColor,
    pub blockquote_border: RgbaColor,
    pub blockquote_bg: RgbaColor,
    pub hr_color: RgbaColor,
    pub table_border: RgbaColor,
    pub table_header_bg: RgbaColor,
    pub error_color: RgbaColor,
    pub warning_color: RgbaColor,
}

impl ThemeColors {
    /// 解析为强类型数值主题；无效字段自动回退默认值。
    pub fn resolve(&self, is_dark: bool) -> ResolvedTheme {
        let def = ThemeColors::default();
        let c = |val: &str, fb: &str| {
            RgbaColor::parse_css(val)
                .or_else(|| RgbaColor::parse_css(fb))
                .unwrap_or(RgbaColor::rgb(0x24, 0x29, 0x2e))
        };
        let scale = |val: &str, fb: f32| -> f32 {
            let s = val.trim();
            if let Some(em) = s.strip_suffix("em") {
                em.trim().parse::<f32>().unwrap_or(fb).clamp(0.5, 4.0)
            } else if let Some(px) = s.strip_suffix("px") {
                (px.trim().parse::<f32>().unwrap_or(16.0) / 16.0).clamp(0.5, 4.0)
            } else {
                fb
            }
        };
        ResolvedTheme {
            is_dark,
            bg: c(&self.bg, &def.bg),
            bg_secondary: c(&self.bg_secondary, &def.bg_secondary),
            bg_tab_active: c(&self.bg_tab_active, &def.bg_tab_active),
            bg_tab_inactive: c(&self.bg_tab_inactive, &def.bg_tab_inactive),
            text: c(&self.text, &def.text),
            text_secondary: c(&self.text_secondary, &def.text_secondary),
            accent: c(&self.accent, &def.accent),
            accent_hover: c(&self.accent_hover, &def.accent_hover),
            border: c(&self.border, &def.border),
            menu_hover_bg: c(&self.menu_hover_bg, &def.menu_hover_bg),
            menu_hover_text: c(&self.menu_hover_text, &def.menu_hover_text),
            status_bg: c(&self.status_bg, &def.status_bg),
            scrollbar_thumb: c(&self.scrollbar_thumb, &def.scrollbar_thumb),
            highlight_bg: c(&self.highlight_bg, &def.highlight_bg),
            cell_selected_bg: c(&self.cell_selected_bg, &def.cell_selected_bg),
            heading_colors: [
                c(&self.heading1_color, &def.heading1_color),
                c(&self.heading2_color, &def.heading2_color),
                c(&self.heading3_color, &def.heading3_color),
                c(&self.heading4_color, &def.heading4_color),
                c(&self.heading5_color, &def.heading5_color),
                c(&self.heading6_color, &def.heading6_color),
            ],
            heading_scales: [
                scale(&self.heading1_size, 2.0),
                scale(&self.heading2_size, 1.5),
                scale(&self.heading3_size, 1.25),
                scale(&self.heading4_size, 1.1),
                scale(&self.heading5_size, 1.0),
                scale(&self.heading6_size, 0.9),
            ],
            code_bg: c(&self.code_bg, &def.code_bg),
            code_block_bg: c(&self.code_block_bg, &def.code_block_bg),
            link_color: c(&self.link_color, &def.link_color),
            link_hover_color: c(&self.link_hover_color, &def.link_hover_color),
            blockquote_border: c(&self.blockquote_border, &def.blockquote_border),
            blockquote_bg: c(&self.blockquote_bg, &def.blockquote_bg),
            hr_color: c(&self.hr_color, &def.hr_color),
            table_border: c(&self.table_border, &def.table_border),
            table_header_bg: c(&self.table_header_bg, &def.table_header_bg),
            error_color: RgbaColor::rgb(0xe7, 0x4c, 0x3c),
            warning_color: RgbaColor::rgb(0xf5, 0xa6, 0x23),
        }
    }
}

/// 从旧版 `.markpure/styles/*.css` 中提取 `--变量: 值;` 覆盖到 `ThemeColors`，并返回未映射的选择器警告。
pub fn apply_workspace_css_vars(colors: &mut ThemeColors, css: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let re = Regex::new(r"--([a-zA-Z0-9_-]+)\s*:\s*([^;\}]+)").unwrap();
    let mut matched = 0usize;
    for cap in re.captures_iter(css) {
        let name = &cap[1];
        let val = cap[2].trim().to_string();
        match name {
            "bg" | "bg-primary" => colors.bg = val,
            "bg-secondary" => colors.bg_secondary = val,
            "text" | "text-primary" => colors.text = val,
            "text-secondary" => colors.text_secondary = val,
            "accent" | "accent-color" => colors.accent = val,
            "accent-hover" => colors.accent_hover = val,
            "border" => colors.border = val,
            "code-bg" => colors.code_bg = val,
            "code-block-bg" => colors.code_block_bg = val,
            "link-color" => colors.link_color = val,
            "blockquote-border" => colors.blockquote_border = val,
            "blockquote-bg" => colors.blockquote_bg = val,
            "heading1-color" | "h1-color" => colors.heading1_color = val,
            "heading2-color" | "h2-color" => colors.heading2_color = val,
            "heading3-color" | "h3-color" => colors.heading3_color = val,
            "heading4-color" | "h4-color" => colors.heading4_color = val,
            "heading5-color" | "h5-color" => colors.heading5_color = val,
            "heading6-color" | "h6-color" => colors.heading6_color = val,
            other => warnings.push(format!("Unsupported CSS variable '--{other}' (migrate to .markpure/theme.json)")),
        }
        matched += 1;
    }
    if matched == 0 && !css.trim().is_empty() {
        warnings.push("Workspace CSS contains no supported '--*' theme variables; use .markpure/theme.json".to_string());
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ThemeId, builtin_theme};

    #[test]
    fn parses_hex_rgb_and_hsl() {
        assert_eq!(RgbaColor::parse_css("#fff"), Some(RgbaColor::rgb(255, 255, 255)));
        assert_eq!(RgbaColor::parse_css("#0969da"), Some(RgbaColor::rgb(9, 105, 218)));
        assert_eq!(
            RgbaColor::parse_css("rgba(9, 105, 218, 0.5)"),
            Some(RgbaColor::new(9, 105, 218, 128))
        );
        let hsl = RgbaColor::parse_css("hsl(78, 62%, 47%)").unwrap();
        assert!(hsl.g > hsl.r && hsl.r > hsl.b);
    }

    #[test]
    fn resolves_all_builtin_themes() {
        for id in ThemeId::all() {
            let t = builtin_theme(*id);
            let r = t.colors.resolve(t.is_dark);
            assert_eq!(r.is_dark, id.is_dark());
        }
    }
}
