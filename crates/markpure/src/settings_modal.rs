//! 两栏设置弹窗（还原原版 720px 设置界面：常规、外观与色卡主题管理、快捷键与关于）。

use crate::actions::bind_user_keymap;
use crate::commands_exec::switch_lang;
use crate::i18n_helpers::theme_label;
use crate::state::{MarkPureWindow, SettingsTab, now_ms};
use crate::theme_bridge::{
    apply_saved_custom_theme, contrast_fg, delete_saved_custom_theme, import_custom_theme,
    mix_rgba, rgba_to_hsla, save_custom_theme_from_inputs,
};
use crate::ui_chrome::{kbd_chip, mini_icon_btn, svg_icon};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled,
    component::{button::{Button, ButtonVariants as _}, h_flex, input::Input, v_flex},
    div, px,
};
use gpui_kit::TestSupportExt as _;

use mt_core::config::TextWidth;
use mt_core::keymap::reset_keybindings;
use mt_core::theme::{RgbaColor, ThemeId, builtin_theme};
use rfd::FileDialog;

pub fn render_settings_modal(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let hover_nav = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let show_saved_flash = win
        .settings_saved_at_ms
        .is_some_and(|ts| now_ms().saturating_sub(ts) < 2500);

    let nav_items = [
        (SettingsTab::General, "settings", win.tr("settings.general", "General")),
        (SettingsTab::Appearance, "palette", win.tr("settings.appearance", "Appearance")),
        (SettingsTab::Shortcuts, "keyboard", win.tr("settings.shortcuts", "Shortcuts")),
        (SettingsTab::About, "info", win.tr("settings.about", "About")),
    ];

    let mut nav = v_flex()
        .w(px(180.0))
        .h_full()
        .p_3()
        .gap_1()
        .bg(rgba_to_hsla(t.bg_secondary))
        .border_r_1()
        .border_color(rgba_to_hsla(t.border))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .pb_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgba_to_hsla(t.text))
                        .child(win.tr("menu.settings", "Settings").to_string()),
                )
                .child(if show_saved_flash {
                    div()
                        .text_xs()
                        .text_color(rgba_to_hsla(RgbaColor::rgb(0x2e, 0xa0, 0x43)))
                        .child(win.tr("settings.saved_flash", "✓ Saved").to_string())
                } else {
                    div()
                }),
        );

    for (idx, (k, icon_name, lbl)) in nav_items.into_iter().enumerate() {
        let act = k == win.settings_tab;
        let fg = if act { contrast_fg(t.accent) } else { t.text };
        nav = nav.child(
            h_flex()
                .id(SharedString::from(format!("st-nav-{idx}")))
                .test_support()
                .px_2p5()
                .py_1p5()
                .gap_2()
                .items_center()
                .rounded_md()
                .cursor_pointer()
                .bg(if act { rgba_to_hsla(t.accent) } else { gpui_kit::transparent_black() })
                .text_color(rgba_to_hsla(fg))
                .hover(move |s| if act { s } else { s.bg(hover_nav) })
                .text_xs()
                .child(svg_icon(icon_name, 14.0, rgba_to_hsla(fg)))
                .child(lbl.to_string())
                .on_click(cx.listener(move |this, _, _w, cx| {
                    this.settings_tab = k;
                    cx.notify();
                })),
        );
    }

    let content: gpui_kit::AnyElement = match win.settings_tab {
        SettingsTab::General => render_general_tab(win, cx).into_any_element(),
        SettingsTab::Appearance => render_appearance_tab(win, cx).into_any_element(),
        SettingsTab::Shortcuts => render_shortcuts_tab(win, cx).into_any_element(),
        SettingsTab::About => render_about_tab(win).into_any_element(),
    };

    h_flex()
        .w(px(720.0))
        .h(px(540.0))
        .overflow_hidden()
        .child(nav)
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .child(
                    h_flex()
                        .justify_end()
                        .px_3()
                        .pt_2()
                        .child(mini_icon_btn(
                            "st-close",
                            "x",
                            win.tr("common.close", "Close"),
                            false,
                            t,
                            cx.listener(|this, _, _w, cx| {
                                this.active_modal = None;
                                cx.notify();
                            }),
                        )),
                )
                .child(div().id("st-content-scroll").test_support().flex_1().overflow_y_scroll().px_5().pb_5().child(content)),
        )
}

fn setting_row(
    label: impl Into<SharedString>,
    control: impl IntoElement,
    t: &mt_core::theme::ResolvedTheme,
) -> impl IntoElement {
    h_flex()
        .justify_between()
        .items_center()
        .py_2p5()
        .border_b_1()
        .border_color(rgba_to_hsla(t.border.with_alpha(0.6)))
        .child(div().text_xs().text_color(rgba_to_hsla(t.text)).child(label.into()))
        .child(control)
}

fn render_general_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let cur_lang = win.active_locale.as_str();

    let lang_ctrl = h_flex()
        .gap_1()
        .child(choice_btn("lang-en", "English", cur_lang == "en", t, cx.listener(|this, _, w, cx| switch_lang(this, "en", w, cx))))
        .child(choice_btn("lang-zh", "简体中文", cur_lang == "zh-CN", t, cx.listener(|this, _, w, cx| switch_lang(this, "zh-CN", w, cx))))
        .child(choice_btn("lang-ja", "日本語", cur_lang == "ja", t, cx.listener(|this, _, w, cx| switch_lang(this, "ja", w, cx))));

    let font_ctrl = h_flex()
        .gap_1p5()
        .items_center()
        .child(Button::new("fs-dec").secondary().compact().label("−").on_click(cx.listener(|this, _, _w, cx| {
            this.config.editor.font_size = this.config.editor.font_size.saturating_sub(1).max(11);
            this.mark_settings_saved();
            this.layout_cache.clear();
            cx.notify();
        })))
        .child(div().w(px(40.0)).text_center().text_xs().child(format!("{}px", win.config.editor.font_size)))
        .child(Button::new("fs-inc").secondary().compact().label("+").on_click(cx.listener(|this, _, _w, cx| {
            this.config.editor.font_size = (this.config.editor.font_size + 1).min(30);
            this.mark_settings_saved();
            this.layout_cache.clear();
            cx.notify();
        })));

    let tw = win.config.editor.text_width;
    let width_ctrl = h_flex()
        .gap_1()
        .child(choice_btn("tw-std", win.tr("settings.text_width.standard", "Standard"), tw == TextWidth::Standard, t, cx.listener(|this, _, _, cx| { this.config.editor.text_width = TextWidth::Standard; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("tw-wide", win.tr("settings.text_width.wide", "Wide"), tw == TextWidth::Wide, t, cx.listener(|this, _, _, cx| { this.config.editor.text_width = TextWidth::Wide; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("tw-full", win.tr("settings.text_width.full", "Full"), tw == TextWidth::Full, t, cx.listener(|this, _, _, cx| { this.config.editor.text_width = TextWidth::Full; this.mark_settings_saved(); cx.notify(); })));

    let tab_ctrl = h_flex()
        .gap_1()
        .child(choice_btn("ts-2", "2", win.config.editor.tab_size == 2, t, cx.listener(|this, _, _, cx| { this.config.editor.tab_size = 2; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("ts-4", "4", win.config.editor.tab_size == 4, t, cx.listener(|this, _, _, cx| { this.config.editor.tab_size = 4; this.mark_settings_saved(); cx.notify(); })));

    let auto_s = win.config.editor.auto_save_interval;
    let autosave_ctrl = h_flex()
        .gap_1()
        .child(choice_btn("as-0", "Off", auto_s == 0, t, cx.listener(|this, _, _, cx| { this.config.editor.auto_save_interval = 0; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("as-15", "15s", auto_s == 15, t, cx.listener(|this, _, _, cx| { this.config.editor.auto_save_interval = 15; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("as-30", "30s", auto_s == 30, t, cx.listener(|this, _, _, cx| { this.config.editor.auto_save_interval = 30; this.mark_settings_saved(); cx.notify(); })));

    let goal = win.config.word_count_goal;
    let goal_ctrl = h_flex()
        .gap_1()
        .child(choice_btn("wg-0", "0", goal == 0, t, cx.listener(|this, _, _, cx| { this.config.word_count_goal = 0; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("wg-500", "500", goal == 500, t, cx.listener(|this, _, _, cx| { this.config.word_count_goal = 500; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("wg-1500", "1500", goal == 1500, t, cx.listener(|this, _, _, cx| { this.config.word_count_goal = 1500; this.mark_settings_saved(); cx.notify(); })))
        .child(choice_btn("wg-5000", "5000", goal == 5000, t, cx.listener(|this, _, _, cx| { this.config.word_count_goal = 5000; this.mark_settings_saved(); cx.notify(); })));

    v_flex()
        .child(setting_row(win.tr("settings.language", "Language").to_string(), lang_ctrl, t))
        .child(setting_row(win.tr("settings.font_size", "Font Size").to_string(), font_ctrl, t))
        .child(setting_row(win.tr("settings.text_width", "Content Width").to_string(), width_ctrl, t))
        .child(setting_row(win.tr("settings.tab_size", "Tab Size").to_string(), tab_ctrl, t))
        .child(setting_row(win.tr("settings.auto_save_interval", "Auto Save (s)").to_string(), autosave_ctrl, t))
        .child(setting_row(win.tr("settings.word_count_goal", "Word Count Goal").to_string(), goal_ctrl, t))
        .child(setting_row(
            win.tr("settings.soft_tabs", "Spaces for Tabs").to_string(),
            toggle_pill("opt-stabs", win.config.editor.soft_tabs, t, cx.listener(|this, _, _, cx| { this.config.editor.soft_tabs = !this.config.editor.soft_tabs; this.mark_settings_saved(); cx.notify(); })),
            t,
        ))
        .child(setting_row(
            win.tr("settings.lint_on_save", "Lint on Save").to_string(),
            toggle_pill("opt-lint", win.config.editor.lint_on_save, t, cx.listener(|this, _, _, cx| { this.config.editor.lint_on_save = !this.config.editor.lint_on_save; this.mark_settings_saved(); cx.notify(); })),
            t,
        ))
        .child(setting_row(
            win.tr("settings.spellcheck_enabled", "Enable Spellcheck").to_string(),
            toggle_pill("opt-spell", win.config.editor.spellcheck_enabled, t, cx.listener(|this, _, _, cx| { this.config.editor.spellcheck_enabled = !this.config.editor.spellcheck_enabled; this.mark_settings_saved(); this.refresh_spellcheck(); cx.notify(); })),
            t,
        ))
        .child(setting_row(
            win.tr("settings.line_numbers", "Line Numbers").to_string(),
            toggle_pill("opt-lnum", win.config.editor.line_numbers, t, cx.listener(|this, _, w, cx| {
                let on = !this.config.editor.line_numbers;
                this.config.editor.line_numbers = on;
                this.mark_settings_saved();
                // 源码模式的行号栏由编辑器组件提供，同步它的开关；所见即所得下一帧重排版即可。
                this.source_editor.update(cx, |s, cx| s.set_line_number(on, w, cx));
                cx.notify();
            })),
            t,
        ))
        .child(setting_row(
            win.tr("settings.soft_breaks", "Soft Line Breaks").to_string(),
            toggle_pill("opt-soft", win.config.editor.soft_breaks, t, cx.listener(|this, _, _, cx| {
                this.config.editor.soft_breaks = !this.config.editor.soft_breaks;
                this.mark_settings_saved();
                // 所有已开标签按新模式重解析并清排版缓存，开关立即生效。
                let on = this.config.editor.soft_breaks;
                for tab in this.manager.tabs.iter_mut() {
                    tab.set_soft_breaks(on);
                }
                this.layout_cache.clear();
                cx.notify();
            })),
            t,
        ))
}

fn render_appearance_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let mut grid = h_flex().gap_2().flex_wrap();
    for &tid in ThemeId::all() {
        let th = builtin_theme(tid);
        let res = th.colors.resolve(tid.is_dark());
        let is_act = win.active_custom_theme_name.is_none() && tid == win.config.theme;
        let lbl = theme_label(&win.translations, tid).to_string();
        let badge = if tid.is_dark() {
            win.tr("settings.theme.badge.dark", "Dark")
        } else {
            win.tr("settings.theme.badge.light", "Light")
        };
        grid = grid.child(
            v_flex()
                .id(SharedString::from(format!("th-card-{}", tid.label())))
                .w(px(154.0))
                .p_2p5()
                .gap_1p5()
                .rounded_lg()
                .cursor_pointer()
                .bg(rgba_to_hsla(res.bg))
                .border_1()
                .border_color(rgba_to_hsla(if is_act { t.accent } else { res.border }))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_xs().text_color(rgba_to_hsla(res.text)).child(lbl))
                        .child(div().text_xs().text_color(rgba_to_hsla(res.text_secondary)).child(badge.to_string())),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .child(swatch_dot(res.bg_secondary, res.border))
                        .child(swatch_dot(res.accent, res.border))
                        .child(swatch_dot(res.heading_colors[0], res.border))
                        .child(swatch_dot(res.heading_colors[2], res.border))
                        .child(swatch_dot(res.heading_colors[4], res.border)),
                )
                .on_click(cx.listener(move |this, _, _w, cx| {
                    this.apply_theme_id(tid, cx);
                })),
        );
    }

    let mut custom_list = v_flex().gap_1p5();
    if win.custom_themes.is_empty() {
        custom_list = custom_list.child(
            div()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("settings.no_custom_themes", "No custom themes saved yet").to_string()),
        );
    } else {
        for (i, ct) in win.custom_themes.iter().enumerate() {
            let ct_apply = ct.clone();
            let ct_del = ct.name.clone();
            let is_act = win.active_custom_theme_name.as_deref() == Some(ct.name.as_str());
            custom_list = custom_list.child(
                h_flex()
                    .id(SharedString::from(format!("ct-row-{i}")))
                    .justify_between()
                    .items_center()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(rgba_to_hsla(if is_act { mix_rgba(t.accent, t.bg_secondary, 0.2) } else { t.bg_secondary }))
                    .border_1()
                    .border_color(rgba_to_hsla(if is_act { t.accent } else { t.border }))
                    .child(div().text_xs().child(ct.name.clone()))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(Button::new(SharedString::from(format!("ct-use-{i}"))).secondary().compact().label(win.tr("action.ok", "Apply").to_string()).on_click(cx.listener(move |this, _, _, cx| apply_saved_custom_theme(this, &ct_apply, cx))))
                            .child(Button::new(SharedString::from(format!("ct-rm-{i}"))).danger().compact().label(win.tr("settings.delete_theme", "Delete").to_string()).on_click(cx.listener(move |this, _, _, cx| delete_saved_custom_theme(this, &ct_del, cx)))),
                    ),
            );
        }
    }

    v_flex()
        .gap_3()
        .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("settings.builtin_theme", "Built-in Themes").to_string()))
        .child(grid)
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .pt_2()
                .border_t_1()
                .border_color(rgba_to_hsla(t.border))
                .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("settings.custom_themes", "Custom Themes").to_string()))
                .child(
                    h_flex()
                        .gap_1p5()
                        .child(Button::new("th-import").secondary().compact().label(win.tr("settings.import_theme", "Import Theme").to_string()).on_click(cx.listener(|this, _, _, cx| import_custom_theme(this, cx))))
                        .child(Button::new("th-export").secondary().compact().label(win.tr("settings.export_json", "Export JSON").to_string()).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = FileDialog::new().set_file_name("theme.json").save_file() {
                                if let Ok(json) = serde_json::to_string_pretty(&builtin_theme(this.config.theme)) {
                                    let _ = std::fs::write(&p, json);
                                }
                                this.status_message = Some(this.tr("status.theme_exported", "Theme exported").to_string());
                                cx.notify();
                            }
                        }))),
                ),
        )
        .child(custom_list)
        .child(
            v_flex()
                .gap_1p5()
                .pt_2()
                .border_t_1()
                .border_color(rgba_to_hsla(t.border))
                .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("settings.custom_theme_overrides", "Quick Theme Customizer").to_string()))
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&win.theme_hex_inputs[0])))
                        .child(div().flex_1().child(Input::new(&win.theme_hex_inputs[1])))
                        .child(div().flex_1().child(Input::new(&win.theme_hex_inputs[2]))),
                )
                .child(
                    Button::new("th-apply")
                        .primary()
                        .label(win.tr("settings.save_custom_theme", "Save Custom Theme").to_string())
                        .on_click(cx.listener(|this, _, _, cx| save_custom_theme_from_inputs(this, cx))),
                ),
        )
}

fn render_shortcuts_tab(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let mut list = v_flex().gap_1();
    for b in &win.keybindings {
        let acc = b.accelerator.clone().unwrap_or_default();
        list = list.child(
            h_flex()
                .justify_between()
                .items_center()
                .py_1p5()
                .border_b_1()
                .border_color(rgba_to_hsla(t.border.with_alpha(0.45)))
                .child(div().text_xs().text_color(rgba_to_hsla(t.text)).child(b.label.clone()))
                .child(kbd_chip(acc, t)),
        );
    }
    v_flex()
        .gap_2p5()
        .child(
            h_flex().justify_end().child(
                Button::new("kb-reset")
                    .secondary()
                    .label(win.tr("settings.reset_to_default", "Reset to Default").to_string())
                    .on_click(cx.listener(|this, _, _w, cx| {
                        this.keybindings = reset_keybindings().unwrap_or_default();
                        bind_user_keymap(&this.keybindings, cx);
                        this.mark_settings_saved();
                        cx.notify();
                    })),
            ),
        )
        .child(list)
}

fn render_about_tab(win: &MarkPureWindow) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    v_flex()
        .items_center()
        .gap_3()
        .py_6()
        .child(
            div()
                .w(px(56.0))
                .h(px(56.0))
                .rounded_xl()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba_to_hsla(mix_rgba(t.accent, t.bg_secondary, 0.18)))
                .child(svg_icon("book-open", 30.0, rgba_to_hsla(t.accent))),
        )
        .child(div().text_lg().text_color(rgba_to_hsla(t.text)).child(concat!("MarkPure v", env!("CARGO_PKG_VERSION"))))
        .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("settings.about_desc", "Pure-Rust GPU-accelerated WYSIWYG Markdown Editor").to_string()))
        .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(win.tr("settings.about_license", "License: Apache-2.0").to_string()))
}

fn swatch_dot(col: RgbaColor, border: RgbaColor) -> impl IntoElement {
    div()
        .w(px(14.0))
        .h(px(14.0))
        .rounded_full()
        .bg(rgba_to_hsla(col))
        .border_1()
        .border_color(rgba_to_hsla(border))
}

fn choice_btn(
    id: &'static str,
    lbl: &str,
    active: bool,
    t: &mt_core::theme::ResolvedTheme,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_2p5()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_xs()
        .border_1()
        .border_color(rgba_to_hsla(if active { t.accent } else { t.border }))
        .bg(rgba_to_hsla(if active { t.accent } else { t.bg_secondary }))
        .text_color(rgba_to_hsla(if active { contrast_fg(t.accent) } else { t.text }))
        .child(lbl.to_string())
        .on_click(on_click)
}

fn toggle_pill(
    id: &'static str,
    on: bool,
    t: &mt_core::theme::ResolvedTheme,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    // test_support：开关可被端到端驱动器按 id 观测与点击。
    div()
        .id(id)
        .test_support()
        .w(px(36.0))
        .h(px(20.0))
        .p_0p5()
        .rounded_full()
        .cursor_pointer()
        .flex()
        .items_center()
        .bg(rgba_to_hsla(if on { t.accent } else { t.border }))
        .child(
            div()
                .w(px(16.0))
                .h(px(16.0))
                .rounded_full()
                .ml(px(if on { 16.0 } else { 0.0 }))
                .bg(rgba_to_hsla(RgbaColor::rgb(255, 255, 255))),
        )
        .on_click(on_click)
}
