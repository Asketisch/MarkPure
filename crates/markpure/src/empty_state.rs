//! 无打开标签页时的三栏欢迎页（还原原版 EmptyState：品牌操作、最近文件列表与快捷键参考）。

use crate::actions::{FileNew, FileOpen, FileOpenWorkspace};
use crate::state::{MarkPureWindow, now_ms};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::ui_chrome::{kbd_chip, svg_icon};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled,
    component::{button::{Button, ButtonVariants as _}, h_flex, v_flex},
    div, px,
};
use gpui_kit::TestSupportExt as _;

use std::path::Path;

pub fn render_empty_state(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.06));
    let mod_sym = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };

    // 列 1：品牌标志与主操作按钮
    let col_brand = v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_3()
        .child(
            div()
                .w(px(64.0))
                .h(px(64.0))
                .rounded_xl()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba_to_hsla(mix_rgba(t.accent, t.bg, 0.14)))
                .child(svg_icon("book-open", 34.0, rgba_to_hsla(t.accent))),
        )
        .child(
            div()
                .text_xl()
                .text_color(rgba_to_hsla(t.text))
                .child(win.tr("empty.welcome", "Welcome to MarkPure").to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("app.description", "A WYSIWYG Markdown Editor").to_string()),
        )
        .child(
            v_flex()
                .w(px(196.0))
                .gap_2()
                .mt_2()
                .child(
                    Button::new("emp-open-dir")
                        .primary()
                        .label(win.tr("empty.open_folder", "Open Folder").to_string())
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(FileOpenWorkspace), cx)),
                )
                .child(
                    Button::new("emp-open-file")
                        .secondary()
                        .label(win.tr("empty.open_file", "Open File").to_string())
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(FileOpen), cx)),
                )
                .child(
                    Button::new("emp-new-file")
                        .ghost()
                        .label(win.tr("empty.new_file", "New File").to_string())
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(FileNew), cx)),
                ),
        );

    // 列 2：最近文件列表
    let mut recent_list = v_flex().gap_1().mt_2();
    if win.config.recent_files.is_empty() {
        recent_list = recent_list.child(
            div()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("empty.no_recent", "No recent files").to_string()),
        );
    } else {
        for (i, p) in win.config.recent_files.iter().take(8).enumerate() {
            let p_open = p.clone();
            let name = Path::new(p)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(p)
                .to_string();
            let dir = Path::new(p)
                .parent()
                .map(|d| d.to_string_lossy().to_string())
                .unwrap_or_default();
            recent_list = recent_list.child(
                v_flex()
                    .id(SharedString::from(format!("emp-rec-{i}")))
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(div().text_xs().text_color(rgba_to_hsla(t.text)).child(name))
                    .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).truncate().child(dir))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let pb = Path::new(&p_open);
                        if this.manager.open_file(pb, this.config.active_workspace_root_id.clone(), this.config.editor.soft_breaks, now_ms()).is_ok() {
                            this.sync_source_editor_from_tab(w, cx);
                            this.refresh_spellcheck();
                            this.save_session_tabs();
                            cx.notify();
                        }
                    })),
            );
        }
    }

    let col_recent = v_flex()
        .flex_1()
        .p_4()
        .rounded_lg()
        .bg(rgba_to_hsla(t.bg_secondary.with_alpha(0.55)))
        .border_1()
        .border_color(rgba_to_hsla(t.border))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgba_to_hsla(t.text_secondary))
                        .child(win.tr("empty.recent_files", "RECENT FILES").to_string()),
                )
                .child(
                    div()
                        .id("emp-clear-rec").test_support()
                        .text_xs()
                        .cursor_pointer()
                        .text_color(rgba_to_hsla(t.accent))
                        .child(win.tr("empty.clear", "Clear").to_string())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.config.recent_files.clear();
                            this.save_config_default();
                            cx.notify();
                        })),
                ),
        )
        .child(recent_list);

    // 列 3：快捷键参考
    let shortcuts = [
        (format!("{mod_sym}⇧P"), win.tr("empty.cmd_palette", "Command Palette")),
        (format!("{mod_sym}P"), win.tr("empty.quick_switcher", "Quick Switcher")),
        (format!("{mod_sym}O"), win.tr("empty.open_file_kb", "Open File")),
        (format!("{mod_sym}S"), win.tr("empty.save", "Save")),
        (format!("{mod_sym}⇧F"), win.tr("empty.search_workspace", "Search in Workspace")),
        (format!("{mod_sym}F"), win.tr("empty.find_in_file", "Find in File")),
        (format!("{mod_sym}\\"), win.tr("empty.toggle_sidebar", "Toggle Sidebar")),
        (format!("{mod_sym},"), win.tr("empty.settings", "Settings")),
    ];
    let mut kb_list = v_flex().gap_2().mt_2();
    for (keys, desc) in shortcuts {
        kb_list = kb_list.child(
            h_flex()
                .justify_between()
                .items_center()
                .child(div().text_xs().text_color(rgba_to_hsla(t.text)).child(desc.to_string()))
                .child(kbd_chip(keys, t)),
        );
    }

    let col_shortcuts = v_flex()
        .flex_1()
        .p_4()
        .rounded_lg()
        .bg(rgba_to_hsla(t.bg_secondary.with_alpha(0.55)))
        .border_1()
        .border_color(rgba_to_hsla(t.border))
        .child(
            div()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("empty.shortcuts", "SHORTCUTS").to_string()),
        )
        .child(kb_list);

    div()
        .flex_1()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_8()
        .child(
            h_flex()
                .w_full()
                .max_w(px(920.0))
                .gap_6()
                .items_stretch()
                .child(col_brand)
                .child(col_recent)
                .child(col_shortcuts),
        )
}
