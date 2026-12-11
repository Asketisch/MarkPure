//! 底部状态栏：模式切换、6 色 Vim 徽章、行列/行数/字数/字符数/阅读时长/字数目标、选区与多光标计数、保存状态与顶底快捷跳转。

use crate::commands_exec::execute_app_command;
use crate::i18n_helpers::{theme_label, view_mode_label, vim_mode_badge};
use crate::state::{MarkPureWindow, now_ms};
use crate::theme_bridge::{contrast_fg, mix_rgba, rgba_to_hsla};
use crate::ui_chrome::mini_icon_btn;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled,
    component::h_flex,
    div, px,
};
use gpui_kit::TestSupportExt as _;

use mp_editor::{AppCommand, ViewMode};

pub fn render_status_bar(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let tab = win.manager.active_tab();
    let mode = win.view_mode();
    let mode_lbl = view_mode_label(&win.translations, mode).to_string();

    let lines = tab.map(|tb| tb.document.len_lines()).unwrap_or(0);
    let words = tab.map(|tb| tb.document.word_count()).unwrap_or(0);
    let chars = tab.map(|tb| tb.document.len_chars()).unwrap_or(0);
    let reading_mins = (words as f32 / 250.0).ceil() as usize;
    let read_lbl = if words == 0 || reading_mins < 1 {
        win.tr("status.reading_less_than_min", "< 1 min").to_string()
    } else {
        win.tr_fmt("status.reading_min", "{n} min", &[("n", &reading_mins.to_string())])
    };

    let head_pos = tab.and_then(|tb| tb.selection.primary_position()).unwrap_or(0);
    let line = tab.map(|tb| tb.document.char_to_line(head_pos) + 1).unwrap_or(1);
    let col = tab
        .map(|tb| head_pos.saturating_sub(tb.document.line_to_char(line - 1)) + 1)
        .unwrap_or(1);
    let ln_col = win.tr_fmt(
        "status.ln_col",
        "Ln {line}, Col {col}",
        &[("line", &line.to_string()), ("col", &col.to_string())],
    );

    let sel_chars = tab
        .and_then(|tb| tb.selection.primary())
        .map(|r| r.to().saturating_sub(r.from()))
        .unwrap_or(0);
    let mc = tab.map(|tb| tb.selection.secondary_count()).unwrap_or(0);

    let goal = win.config.word_count_goal;
    let goal_lbl = if goal > 0 {
        let pct = ((words as f32 / goal as f32) * 100.0).min(999.0).round() as u32;
        Some(win.tr_fmt(
            "status.word_goal",
            "{current} / {goal} ({pct}%)",
            &[
                ("current", &words.to_string()),
                ("goal", &goal.to_string()),
                ("pct", &pct.to_string()),
            ],
        ))
    } else {
        None
    };

    let enc = tab
        .map(|tb| tb.document.encoding().label().to_string())
        .unwrap_or_else(|| "UTF-8".into());
    let le = tab
        .map(|tb| {
            if matches!(tb.document.line_ending(), mt_core::document::LineEnding::Crlf) {
                "CRLF"
            } else {
                "LF"
            }
        })
        .unwrap_or("LF");

    let save_lbl = if let Some(tb) = tab {
        if tb.document.is_dirty() {
            format!("● {}", win.tr("status.unsaved", "Unsaved"))
        } else if let Some(ts) = win.last_saved_ms {
            let mins = now_ms().saturating_sub(ts) / 60_000;
            if mins == 0 {
                win.tr("status.saved_just_now", "Saved").to_string()
            } else {
                win.tr_fmt("status.saved_minutes_ago", "Saved {n}m ago", &[("n", &mins.to_string())])
            }
        } else {
            win.tr("status.saved_just_now", "Saved").to_string()
        }
    } else {
        String::new()
    };

    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.status_bg, 0.08));
    let mut left = h_flex().gap_2p5().items_center();

    // 视图模式芯片（点击在 WYSIWYG/Source/Split 间循环）
    left = left.child(
        div()
            .id("st-mode-chip").test_support()
            .px_1p5()
            .py_0p5()
            .rounded_sm()
            .cursor_pointer()
            .bg(rgba_to_hsla(mix_rgba(t.accent, t.status_bg, 0.16)))
            .text_color(rgba_to_hsla(t.accent))
            .child(mode_lbl)
            .on_click(cx.listener(|w, _, win, cx| {
                if let Some(tab) = w.manager.active_tab_mut() {
                    tab.view_mode = match tab.view_mode {
                        ViewMode::Wysiwyg => ViewMode::Source,
                        ViewMode::Source => ViewMode::Split,
                        ViewMode::Split | ViewMode::Preview => ViewMode::Wysiwyg,
                    };
                }
                w.sync_source_editor_from_tab(win, cx);
                cx.notify();
            })),
    );

    // Vim 6 色模式徽章
    if win.config.vim_mode {
        let vm = tab.map(|tb| tb.vim.mode).unwrap_or(mp_vim::VimMode::Normal);
        let (v_lbl, v_bg) = vim_mode_badge(&win.translations, vm);
        let v_fg = contrast_fg(v_bg);
        left = left.child(
            div()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .bg(rgba_to_hsla(v_bg))
                .text_color(rgba_to_hsla(v_fg))
                .child(v_lbl.to_string()),
        );
    }

    if tab.is_some() {
        let stats = format!(
            "{lines} {} · {words} {} · {chars} {} · {read_lbl}",
            win.tr("status.lines", "lines"),
            win.tr("status.words", "words"),
            win.tr("status.chars", "chars"),
        );
        left = left
            .child(div().child(ln_col))
            .child(div().child(stats));

        if let Some(gl) = goal_lbl {
            left = left.child(div().text_color(rgba_to_hsla(t.accent)).child(gl));
        }
        if sel_chars > 0 {
            left = left.child(
                div()
                    .text_color(rgba_to_hsla(t.accent))
                    .child(format!("{}: {sel_chars}", win.tr("status.selection", "Selected"))),
            );
        }
        if mc > 0 {
            left = left.child(
                div()
                    .text_color(rgba_to_hsla(t.warning_color))
                    .child(format!("{} ({})", win.tr("status.multi_cursor", "Multi-cursor"), mc + 1)),
            );
        }
    }

    if let Some(msg) = &win.status_message {
        left = left.child(div().text_color(rgba_to_hsla(t.accent)).child(msg.clone()));
    }

    let theme_name = win
        .active_custom_theme_name
        .clone()
        .unwrap_or_else(|| theme_label(&win.translations, win.config.theme).to_string());

    let right = h_flex()
        .gap_2p5()
        .items_center()
        .child(div().child(save_lbl))
        .child(div().child(format!("{enc} · {le}")))
        .child(
            div()
                .id("st-vim-btn").test_support()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .text_color(rgba_to_hsla(if win.config.vim_mode { t.accent } else { t.text_secondary }))
                .child(if win.config.vim_mode { "Vim ✓" } else { "Vim" })
                .on_click(cx.listener(|w, _, win, cx| {
                    execute_app_command(w, AppCommand::ViewToggleVimMode, win, cx);
                })),
        )
        .child(
            div()
                .id("st-theme-btn").test_support()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(theme_name)
                .on_click(cx.listener(|w, _, win, cx| {
                    execute_app_command(w, AppCommand::ThemeCycle, win, cx);
                })),
        )
        .child(
            h_flex()
                .gap_0p5()
                .items_center()
                .child(mini_icon_btn(
                    "st-jump-top",
                    "arrow-up",
                    win.tr("status.jump_top_tooltip", "Jump to top"),
                    false,
                    t,
                    cx.listener(|w, _, _, cx| {
                        if let Some(tb) = w.manager.active_tab_mut() {
                            tb.scroll_y = 0.0;
                            tb.selection = mt_core::selection::Selection::single(0);
                        }
                        cx.notify();
                    }),
                ))
                .child(mini_icon_btn(
                    "st-jump-bot",
                    "arrow-down",
                    win.tr("status.jump_bottom_tooltip", "Jump to bottom"),
                    false,
                    t,
                    cx.listener(|w, _, _, cx| {
                        let max_y = (w.laid_doc.total_height - 260.0).max(0.0);
                        if let Some(tb) = w.manager.active_tab_mut() {
                            tb.scroll_y = max_y;
                            let end = tb.document.len_chars();
                            tb.selection = mt_core::selection::Selection::single(end);
                        }
                        cx.notify();
                    }),
                )),
        );

    h_flex()
        .h(px(26.0))
        .px_3()
        .items_center()
        .justify_between()
        .bg(rgba_to_hsla(t.status_bg))
        .border_t_1()
        .border_color(rgba_to_hsla(t.border))
        .text_xs()
        .text_color(rgba_to_hsla(t.text_secondary))
        .child(left)
        .child(right)
}
