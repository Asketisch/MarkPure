//! 桌面端国际化辅助函数：插值格式化、视图/Vim/主题/快捷插入本地化与多语欢迎文档。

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

/// 根据当前语言生成默认欢迎文档（完整展示标题、任务列表、公式、表格、引用与 Mermaid）。
pub fn welcome_document(locale: &str) -> &'static str {
    match locale {
        "zh-CN" => "# 欢迎使用 MarkPure\n\n纯 Rust GPU 渲染的跨平台所见即所得 Markdown 编辑器，支持 ==实时语法揭示==、多主题配色与三语界面。\n\n## 核心特性\n\n- [x] `gpui` + `mp_typeset` 实时 GPU 混合排版与字距连字优化\n- [x] 纯 Rust TeX 数学公式：$E = mc^2$ 与 $\\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}$\n- [x] 纯 Rust Mermaid 矢量图、Vim 模式、多光标与分支撤销树\n\n> [!TIP]\n> 输入 `/` 或 `@` 快速插入块元素，输入 `[[` 自动补全工作区 Wiki 链接，按 `⌘⇧P` 打开命令面板。\n\n| 模块 | 职责 | 状态 |\n| :--- | :--- | :---: |\n| `mp_typeset` | 块级、行内、公式与矢量图排版 | ✅ |\n| `mp_editor` | 多标签、工作区索引与命令中心 | ✅ |\n| `mt_core` | 7 套内置主题与三语国际化 | ✅ |\n\n```mermaid\nflowchart LR\n  Edit[Rope 源码] --> Parse[AST + SourceMap]\n  Parse --> Typeset[mp_typeset]\n  Typeset --> GPU[GPUI 帧缓存]\n```\n",
        "ja" => "# MarkPure へようこそ\n\n純 Rust・GPU 描画のクロスプラットフォーム WYSIWYG Markdown エディタ。==リアルタイム構文展開==・7 種のテーマ・多言語 UI を標準搭載しています。\n\n## 主な機能\n\n- [x] `gpui` + `mp_typeset` による高速 GPU レイアウトとカーニング最適化\n- [x] 純 Rust TeX 数式：$E = mc^2$ および $\\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}$\n- [x] 純 Rust Mermaid ベクター図・Vim モード・マルチカーソル・分岐アンドゥツリー\n\n> [!TIP]\n> `/` または `@` でクイック挿入、`[[` で Wiki リンク補完、`⌘⇧P` でコマンドパレットを開けます。\n\n| モジュール | 役割 | 状態 |\n| :--- | :--- | :---: |\n| `mp_typeset` | ブロック・インライン・数式・図の組版 | ✅ |\n| `mp_editor` | マルチタブ・ワークスペース・コマンド | ✅ |\n| `mt_core` | 7 種の内蔵テーマと多言語対応 | ✅ |\n\n```mermaid\nflowchart LR\n  Edit[Rope ソース] --> Parse[AST + SourceMap]\n  Parse --> Typeset[mp_typeset]\n  Typeset --> GPU[GPUI 描画]\n```\n",
        _ => "# Welcome to MarkPure\n\nA pure-Rust GPU-accelerated WYSIWYG Markdown editor with ==instant syntax reveal==, 7 built-in themes, and full i18n.\n\n## Highlights\n\n- [x] Real-time `gpui` + `mp_typeset` hybrid typesetting with crisp typography\n- [x] Pure-Rust TeX math: $E = mc^2$ and $\\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}$\n- [x] Native Mermaid vector diagrams, Vim mode, multi-cursor, and branching undo tree\n\n> [!TIP]\n> Type `/` or `@` for quick insert, `[[` for workspace wiki links, or press `⌘⇧P` to open the Command Palette.\n\n| Crate | Responsibility | Status |\n| :--- | :--- | :---: |\n| `mp_typeset` | Block, inline, math & Mermaid vector layout | ✅ |\n| `mp_editor` | Multi-tab sessions, workspace index & commands | ✅ |\n| `mt_core` | 7 built-in themes & en/zh-CN/ja i18n | ✅ |\n\n```mermaid\nflowchart LR\n  Edit[Rope Source] --> Parse[AST + SourceMap]\n  Parse --> Typeset[mp_typeset]\n  Typeset --> GPU[GPUI Frame Cache]\n```\n",
    }
}
