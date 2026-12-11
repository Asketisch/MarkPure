//! 桌面端国际化辅助函数：插值格式化、视图/Vim/主题/快捷插入本地化。

use mp_editor::{QuickInsertItem, ViewMode};
use mp_typeset::TypesetLabels;
use mp_vim::VimMode;
use mt_core::theme::{RgbaColor, ThemeId};
use std::collections::HashMap;

pub fn tr_map<'a>(map: &'a HashMap<String, String>, key: &'a str, fallback: &'a str) -> &'a str {
    map.get(key).map(String::as_str).unwrap_or(fallback)
}

pub fn tr_fmt(
    map: &HashMap<String, String>,
    key: &str,
    fallback: &str,
    vars: &[(&str, &str)],
) -> String {
    let mut out = tr_map(map, key, fallback).to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

pub fn default_ui_font() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        ".SystemUIFont"
    }
    #[cfg(target_os = "windows")]
    {
        "Segoe UI"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Sans"
    }
}

pub fn theme_label(map: &HashMap<String, String>, id: ThemeId) -> &str {
    match id {
        ThemeId::Light => tr_map(map, "settings.theme.cadmium", "Cadmium Light"),
        ThemeId::Dark => tr_map(map, "settings.theme.dark", "Dark"),
        ThemeId::OneDark => tr_map(map, "settings.theme.one_dark", "One Dark"),
        ThemeId::Graphite => tr_map(map, "settings.theme.graphite", "Graphite"),
        ThemeId::Ulysses => tr_map(map, "settings.theme.ulysses", "Ulysses"),
        ThemeId::MaterialDark => tr_map(map, "settings.theme.material_dark", "Material Dark"),
        ThemeId::BlueTopaz => tr_map(map, "settings.theme.blue_topaz", "Blue Topaz"),
    }
}

pub fn view_mode_label(map: &HashMap<String, String>, mode: ViewMode) -> &str {
    match mode {
        ViewMode::Wysiwyg => tr_map(map, "mode.wysiwyg", "WYSIWYG"),
        ViewMode::Source => tr_map(map, "mode.source", "Source"),
        ViewMode::Split => tr_map(map, "mode.split", "Split"),
        ViewMode::Preview => tr_map(map, "mode.preview", "Preview"),
    }
}

/// 返回本地化 Vim 模式名与原版一致的 6 色芯片背景色。
pub fn vim_mode_badge(map: &HashMap<String, String>, mode: VimMode) -> (&str, RgbaColor) {
    match mode {
        VimMode::Normal => (tr_map(map, "status.vim_normal", "NORMAL"), RgbaColor::rgb(0x6e, 0x76, 0x81)),
        VimMode::Insert => (tr_map(map, "status.vim_insert", "INSERT"), RgbaColor::rgb(0x2e, 0x7d, 0x32)),
        VimMode::Visual => (tr_map(map, "status.vim_visual", "VISUAL"), RgbaColor::rgb(0x15, 0x65, 0xc0)),
        VimMode::VisualLine => (tr_map(map, "status.vim_visual_line", "V-LINE"), RgbaColor::rgb(0x6a, 0x1b, 0x9a)),
        VimMode::VisualBlock => (tr_map(map, "status.vim_visual_block", "V-BLOCK"), RgbaColor::rgb(0xc6, 0x28, 0x28)),
        VimMode::Replace => (tr_map(map, "status.vim_replace", "REPLACE"), RgbaColor::rgb(0xef, 0x6c, 0x00)),
    }
}

pub fn typeset_labels<'a>(map: &'a HashMap<String, String>) -> TypesetLabels<'a> {
    TypesetLabels {
        toc_title: tr_map(map, "typeset.toc_title", "Table of Contents"),
        copy_label: tr_map(map, "typeset.copy", "Copy"),
        zoom_label: tr_map(map, "typeset.zoom", "Zoom"),
        frontmatter_label: tr_map(map, "typeset.frontmatter", "FRONTMATTER"),
        callout_note: tr_map(map, "callout.note", "Note"),
        callout_tip: tr_map(map, "callout.tip", "Tip"),
        callout_important: tr_map(map, "callout.important", "Important"),
        callout_warning: tr_map(map, "callout.warning", "Warning"),
        callout_caution: tr_map(map, "callout.caution", "Caution"),
    }
}

pub fn quick_insert_text<'a>(
    map: &'a HashMap<String, String>,
    item: &'static QuickInsertItem,
) -> (&'a str, &'a str, &'a str) {
    let title_key = format!("quick_insert.{}_title", item.id);
    let sub_key = format!("quick_insert.{}_subtitle", item.id);
    let cat_key = match item.category {
        "Basic" => "quick_insert.category_basic",
        "Headings" => "quick_insert.category_headings",
        "Advanced" => "quick_insert.category_advanced",
        "Lists" => "quick_insert.category_lists",
        _ => "quick_insert.category_insert",
    };
    let title = map.get(&title_key).map(String::as_str).unwrap_or(item.title);
    let subtitle = map.get(&sub_key).map(String::as_str).unwrap_or(item.subtitle);
    let cat = tr_map(map, cat_key, item.category);
    (title, subtitle, cat)
}

