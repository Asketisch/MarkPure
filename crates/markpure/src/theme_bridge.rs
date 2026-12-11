//! 主题桥接：将 `mt_core::ResolvedTheme` 与工作区 `.markpure` CSS 覆写同步至 GPUI Component 主题树与 `mp_typeset`。

use crate::state::MarkPureWindow;
use gpui_kit::{
    App, Context, Hsla, Rgba,
    component::theme::{Theme, ThemeMode},
};
use mt_core::theme::{
    ResolvedTheme, RgbaColor, Theme as CoreTheme, builtin_theme, delete_custom_theme,
    import_theme_from_path, load_custom_themes, save_custom_theme,
};
use rfd::FileDialog;
use std::hash::{Hash, Hasher};

pub fn rgba_to_hsla(c: RgbaColor) -> Hsla {
    Rgba {
        r: c.r as f32 / 255.0,
        g: c.g as f32 / 255.0,
        b: c.b as f32 / 255.0,
        a: c.a as f32 / 255.0,
    }
    .into()
}

/// 在给定背景色上选择高对比度前景色（避免亮强调色如 Blue Topaz `#61afef` 配白字发灰）。
pub fn contrast_fg(bg: RgbaColor) -> RgbaColor {
    let lum = 0.2126 * (bg.r as f32) + 0.7152 * (bg.g as f32) + 0.0722 * (bg.b as f32);
    if lum > 150.0 {
        RgbaColor::rgb(0x1e, 0x22, 0x2a)
    } else {
        RgbaColor::rgb(0xff, 0xff, 0xff)
    }
}

/// 将强调色与背景色做线性混合，生成克制的选中/悬停淡底色。
pub fn mix_rgba(fg: RgbaColor, bg: RgbaColor, ratio: f32) -> RgbaColor {
    let r = ratio.clamp(0.0, 1.0);
    let inv = 1.0 - r;
    RgbaColor::rgb(
        (fg.r as f32 * r + bg.r as f32 * inv).round() as u8,
        (fg.g as f32 * r + bg.g as f32 * inv).round() as u8,
        (fg.b as f32 * r + bg.b as f32 * inv).round() as u8,
    )
}

pub fn resolved_theme_hash(t: &ResolvedTheme) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.is_dark.hash(&mut h);
    for c in [
        t.bg,
        t.bg_secondary,
        t.bg_tab_active,
        t.bg_tab_inactive,
        t.text,
        t.text_secondary,
        t.accent,
        t.accent_hover,
        t.border,
        t.menu_hover_bg,
        t.menu_hover_text,
        t.status_bg,
        t.scrollbar_thumb,
        t.highlight_bg,
        t.cell_selected_bg,
        t.code_bg,
        t.code_block_bg,
        t.link_color,
        t.link_hover_color,
        t.blockquote_border,
        t.blockquote_bg,
        t.hr_color,
        t.table_border,
        t.table_header_bg,
    ] {
        c.to_u32_rgba().hash(&mut h);
    }
    for c in &t.heading_colors {
        c.to_u32_rgba().hash(&mut h);
    }
    for s in &t.heading_scales {
        s.to_bits().hash(&mut h);
    }
    h.finish()
}

pub fn apply_to_gpui(resolved: &ResolvedTheme, cx: &mut App) {
    let target_mode = if resolved.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    if Theme::global(cx).mode != target_mode {
        Theme::change(target_mode, None, cx);
    }

    let bg = rgba_to_hsla(resolved.bg);
    let bg2 = rgba_to_hsla(resolved.bg_secondary);
    let fg = rgba_to_hsla(resolved.text);
    let fg2 = rgba_to_hsla(resolved.text_secondary);
    let accent = rgba_to_hsla(resolved.accent);
    let accent_hover = rgba_to_hsla(resolved.accent_hover);
    let accent_fg = rgba_to_hsla(contrast_fg(resolved.accent));
    let border = rgba_to_hsla(resolved.border);
    let soft_hover = rgba_to_hsla(mix_rgba(resolved.text, resolved.bg_secondary, 0.08));
    let status = rgba_to_hsla(resolved.status_bg);
    let tab_active = rgba_to_hsla(resolved.bg_tab_active);
    let tab_inactive = rgba_to_hsla(resolved.bg_tab_inactive);
    let sel = rgba_to_hsla(mix_rgba(resolved.accent, resolved.bg, 0.22));
    let scroll_thumb = rgba_to_hsla(resolved.scrollbar_thumb);
    let warn = rgba_to_hsla(resolved.warning_color);
    let err = rgba_to_hsla(resolved.error_color);

    Theme::update(cx, |theme| {
        let c = &mut theme.colors;
        c.background = bg;
        c.foreground = fg;
        c.muted = bg2;
        c.muted_foreground = fg2;
        c.secondary = bg2;
        c.secondary_foreground = fg;
        c.secondary_hover = soft_hover;
        c.accent = accent;
        c.accent_foreground = accent_fg;
        c.primary = accent;
        c.primary_hover = accent_hover;
        c.primary_foreground = accent_fg;
        c.border = border;
        c.input = border;
        c.ring = accent;
        c.caret = accent;
        c.selection = sel;
        c.link = rgba_to_hsla(resolved.link_color);
        c.link_hover = rgba_to_hsla(resolved.link_hover_color);
        c.sidebar = bg2;
        c.sidebar_foreground = fg;
        c.sidebar_border = border;
        c.sidebar_accent = soft_hover;
        c.sidebar_accent_foreground = fg;
        c.tab_bar = tab_inactive;
        c.tab = tab_inactive;
        c.tab_foreground = fg2;
        c.tab_active = tab_active;
        c.tab_active_foreground = fg;
        c.status_bar = status;
        c.status_bar_border = border;
        c.popover = bg;
        c.popover_foreground = fg;
        c.list = bg2;
        c.list_hover = soft_hover;
        c.list_active = sel;
        c.scrollbar = bg2;
        c.scrollbar_thumb = scroll_thumb;
        c.scrollbar_thumb_hover = fg2;
        c.warning = warn;
        c.danger = err;
    });
}

pub fn import_custom_theme(win: &mut MarkPureWindow, cx: &mut Context<MarkPureWindow>) {
    if let Some(p) = FileDialog::new().add_filter("Theme JSON", &["json"]).pick_file() {
        match import_theme_from_path(&p.to_string_lossy()) {
            Ok(_) => {
                win.custom_themes = load_custom_themes();
                win.status_message = Some(win.tr("status.theme_imported", "Theme imported").to_string());
            }
            Err(e) => win.status_message = Some(e),
        }
        cx.notify();
    }
}

pub fn save_custom_theme_from_inputs(win: &mut MarkPureWindow, cx: &mut Context<MarkPureWindow>) {
    let mut th = builtin_theme(win.config.theme);
    let bg = win.theme_hex_inputs[0].read(cx).value().trim().to_string();
    let fg = win.theme_hex_inputs[1].read(cx).value().trim().to_string();
    let ac = win.theme_hex_inputs[2].read(cx).value().trim().to_string();
    if !bg.is_empty() { th.colors.bg = bg; }
    if !fg.is_empty() { th.colors.text = fg; }
    if !ac.is_empty() { th.colors.accent = ac; }
    let idx = win.custom_themes.len() + 1;
    th.name = format!("{} {idx}", win.tr("settings.custom_theme_name", "Custom Theme"));
    th.is_dark = win.config.theme.is_dark();
    let _ = save_custom_theme(&th);
    win.custom_themes = load_custom_themes();
    win.apply_custom_theme(&th, cx);
    win.mark_settings_saved();
    win.status_message = Some(win.tr("status.theme_saved", "Custom theme saved").to_string());
    cx.notify();
}

pub fn delete_saved_custom_theme(win: &mut MarkPureWindow, name: &str, cx: &mut Context<MarkPureWindow>) {
    if delete_custom_theme(name).is_ok() {
        win.custom_themes = load_custom_themes();
        if win.active_custom_theme_name.as_deref() == Some(name) {
            win.active_custom_theme_name = None;
            win.rebuild_theme(cx);
        }
        win.status_message = Some(win.tr("status.theme_deleted", "Custom theme deleted").to_string());
    }
    cx.notify();
}

pub fn apply_saved_custom_theme(win: &mut MarkPureWindow, th: &CoreTheme, cx: &mut Context<MarkPureWindow>) {
    win.apply_custom_theme(th, cx);
    win.mark_settings_saved();
}
