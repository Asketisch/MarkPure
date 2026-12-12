//! 居中模态窗口集合：命令面板（含键盘选择与分类）、快速切换器、两栏设置、代码片段、真实矢量 Mermaid 缩放预览及文件对话框。

use crate::commands_exec::{execute_app_command, open_path_in_manager, save_active_tab};
use crate::i18n_helpers::default_ui_font;
use crate::settings_modal::render_settings_modal;
use crate::state::{MarkPureWindow, ModalKind, now_ms};
use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use crate::ui_chrome::{kbd_chip, mini_icon_btn, svg_icon};
use crate::workspace_transitions::{WorkspaceIntent, apply as apply_workspace_intent};
use crate::{wysiwyg_canvas::{paint_display_items_standalone, pf}, wysiwyg_measurer::GpuiMeasurer};
use gpui_kit::{
    ClipboardItem, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window, canvas,
    component::{button::{Button, ButtonVariants as _}, h_flex, input::Input, v_flex},
    div, px,
};
use mp_editor::{expand_snippet_template, insert_inline_text, load_snippets, search_commands};
use mp_typeset::{diagram_to_svg, layout_mermaid};
use mt_core::dirs::app_config_dir;
use mt_core::theme::RgbaColor;
use std::path::Path;

pub fn render_active_modal(
    win: &MarkPureWindow,
    modal: &ModalKind,
    _window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let is_settings = matches!(modal, ModalKind::Settings);
    let is_diagram = matches!(modal, ModalKind::DiagramZoom(_));
    let is_palette = matches!(modal, ModalKind::CommandPalette | ModalKind::QuickSwitcher);

    let body: gpui_kit::AnyElement = match modal {
        ModalKind::CommandPalette => render_command_palette(win, cx).into_any_element(),
        ModalKind::QuickSwitcher => render_quick_switcher(win, cx).into_any_element(),
        ModalKind::Settings => render_settings_modal(win, cx).into_any_element(),
        ModalKind::Snippets => render_snippets_modal(win, cx).into_any_element(),
        ModalKind::LinkPrompt => render_link_prompt(win, cx).into_any_element(),
        ModalKind::NewFilePrompt => render_new_file_prompt(win, cx).into_any_element(),
        ModalKind::NewFolderPrompt(parent) => render_new_folder_prompt(win, parent, cx).into_any_element(),
        ModalKind::RenameFilePrompt(old_path) => render_rename_prompt(win, old_path, cx).into_any_element(),
        ModalKind::UnsavedClose(tid) => render_unsaved_dialog(win, tid, cx).into_any_element(),
        ModalKind::ExternalConflict(tid) => render_conflict_dialog(win, tid, cx).into_any_element(),
        ModalKind::DiagramZoom(src) => render_diagram_zoom(win, src, cx).into_any_element(),
    };

    let card_w = if is_settings { px(720.0) } else if is_diagram { px(780.0) } else if is_palette { px(580.0) } else { px(460.0) };

    let mut card = div()
        .id("modal-card").test_support()
        .w(card_w)
        .max_h(px(640.0))
        .rounded_xl()
        .border_1()
        .border_color(rgba_to_hsla(t.border))
        .bg(rgba_to_hsla(t.bg))
        .overflow_hidden()
        .on_click(|_, _w, _cx| {});
    card = if is_settings { card.child(body) } else { card.p_4().overflow_y_scroll().child(body) };

    let backdrop = div()
        .id("modal-backdrop").test_support()
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .bg(rgba_to_hsla(RgbaColor::new(0, 0, 0, 140)))
        .on_click(cx.listener(|this, _, _w, cx| { this.active_modal = None; cx.notify(); }));
    if is_palette { backdrop.items_start().pt(px(84.0)).child(card) } else { backdrop.items_center().child(card) }
}

fn render_command_palette(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let q = win.modal_query_input.read(cx).value().to_string();
    let results = search_commands(&q, &win.translations);
    let sel_idx = win.modal_selected_idx.min(results.len().saturating_sub(1));
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.08));
    let sel_bg = rgba_to_hsla(mix_rgba(t.accent, t.bg, 0.18));

    let mut list = v_flex().id("cp-list").test_support().gap_0p5().mt_2().max_h(px(380.0)).overflow_y_scroll();
    if results.is_empty() {
        list = list.child(
            div()
                .py_6()
                .text_center()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("palette.no_results", "No results").to_string()),
        );
    } else {
        for (i, (desc, title)) in results.into_iter().take(24).enumerate() {
            let cmd = desc.cmd;
            let is_sel = i == sel_idx;
            let cat = win.tr(desc.category_key, "").to_string();
            let kb = win.keybindings.iter().find(|k| k.id == desc.id).and_then(|k| k.accelerator.clone());
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("cp-{i}")))
                    .justify_between()
                    .items_center()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if is_sel { sel_bg } else { gpui_kit::transparent_black() })
                    .hover(move |s| if is_sel { s } else { s.bg(hover_bg) })
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(cat))
                            .child(div().text_xs().text_color(rgba_to_hsla(if is_sel { t.accent } else { t.text })).child(title)),
                    )
                    .child(if let Some(acc) = kb {
                        kbd_chip(acc, t).into_any_element()
                    } else {
                        div().into_any_element()
                    })
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.active_modal = None;
                        execute_app_command(this, cmd, w, cx);
                    })),
            );
        }
    }
    v_flex()
        .gap_2()
        .child(
            h_flex()
                .gap_1p5()
                .items_center()
                .child(svg_icon("command", 14.0, rgba_to_hsla(t.accent)))
                .child(div().text_sm().child(win.tr("palette.aria_label", "Command Palette").to_string())),
        )
        .child(Input::new(&win.modal_query_input))
        .child(list)
}

fn render_quick_switcher(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let q = win.modal_query_input.read(cx).value().to_string();
    let files = win.hub.quick_switcher(&q, &win.config.recent_files);
    let sel_idx = win.modal_selected_idx.min(files.len().saturating_sub(1));
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.08));
    let sel_bg = rgba_to_hsla(mix_rgba(t.accent, t.bg, 0.18));

    let mut list = v_flex().id("qs-list").test_support().gap_0p5().mt_2().max_h(px(380.0)).overflow_y_scroll();
    if files.is_empty() {
        list = list.child(
            div()
                .py_6()
                .text_center()
                .text_xs()
                .text_color(rgba_to_hsla(t.text_secondary))
                .child(win.tr("palette.no_results", "No results").to_string()),
        );
    } else {
        for (i, p) in files.into_iter().take(24).enumerate() {
            let p_clone = p.clone();
            let is_sel = i == sel_idx;
            let name = Path::new(&p).file_name().and_then(|s| s.to_str()).unwrap_or(&p).to_string();
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("qs-{i}")))
                    .justify_between()
                    .items_center()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if is_sel { sel_bg } else { gpui_kit::transparent_black() })
                    .hover(move |s| if is_sel { s } else { s.bg(hover_bg) })
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(svg_icon("file-text", 13.5, rgba_to_hsla(if is_sel { t.accent } else { t.text_secondary })))
                            .child(div().text_xs().text_color(rgba_to_hsla(if is_sel { t.accent } else { t.text })).child(name)),
                    )
                    .child(div().max_w(px(260.0)).truncate().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(p))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.active_modal = None;
                        open_path_in_manager(this, Path::new(&p_clone), w, cx);
                        cx.notify();
                    })),
            );
        }
    }
    v_flex()
        .gap_2()
        .child(
            h_flex()
                .gap_1p5()
                .items_center()
                .child(svg_icon("search", 14.0, rgba_to_hsla(t.accent)))
                .child(div().text_sm().child(win.tr("palette.switcher_aria", "Quick Switcher").to_string())),
        )
        .child(Input::new(&win.modal_query_input))
        .child(list)
}

fn render_snippets_modal(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let snips = load_snippets(app_config_dir().as_deref());
    let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg_secondary, 0.08));
    let mut list = v_flex().gap_2().mt_2();
    for (i, s) in snips.into_iter().enumerate() {
        let body = s.body.clone();
        list = list.child(
            v_flex()
                .id(SharedString::from(format!("snip-{i}")))
                .p_2p5()
                .gap_1()
                .rounded_md()
                .bg(rgba_to_hsla(t.bg_secondary))
                .border_1()
                .border_color(rgba_to_hsla(t.border))
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(div().text_xs().text_color(rgba_to_hsla(t.accent)).child(s.name))
                .child(div().text_xs().text_color(rgba_to_hsla(t.text_secondary)).child(body.clone()))
                .on_click(cx.listener(move |this, _, _w, cx| {
                    this.active_modal = None;
                    let expanded = expand_snippet_template(&body, now_ms() / 1000);
                    if let Some(tab) = this.manager.active_tab_mut() {
                        insert_inline_text(tab, &expanded, now_ms());
                    }
                    cx.notify();
                })),
        );
    }
    v_flex()
        .gap_2()
        .child(div().text_sm().child(win.tr("cmd.insert.snippet", "Insert Snippet").to_string()))
        .child(list)
}

fn render_link_prompt(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("dialog.insert_link", "Insert Markdown Link").to_string()))
        .child(Input::new(&win.modal_query_input))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("lp-cancel").secondary().label(win.tr("action.cancel", "Cancel").to_string()).on_click(cx.listener(|this, _, _w, cx| {
                    this.active_modal = None;
                    cx.notify();
                })))
                .child(Button::new("lp-ok").primary().label(win.tr("dialog.insert", "Insert").to_string()).on_click(cx.listener(|this, _, _w, cx| {
                    let url = this.modal_query_input.read(cx).value().to_string();
                    this.active_modal = None;
                    if let Some(tab) = this.manager.active_tab_mut() {
                        let md = format!("[link]({})", if url.is_empty() { "https://example.com" } else { url.as_str() });
                        insert_inline_text(tab, &md, now_ms());
                    }
                    cx.notify();
                }))),
        )
}

fn render_new_file_prompt(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("dialog.new_file_workspace", "New File in Workspace").to_string()))
        .child(Input::new(&win.modal_query_input))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("nf-cancel").secondary().label(win.tr("action.cancel", "Cancel").to_string()).on_click(cx.listener(|this, _, _, cx| { this.active_modal = None; cx.notify(); })))
                .child(Button::new("nf-ok").primary().label(win.tr("dialog.create", "Create").to_string()).on_click(cx.listener(|this, _, w, cx| {
                    let name = this.modal_query_input.read(cx).value().to_string();
                    this.active_modal = None;
                    if let Some(root) = this.config.get_active_workspace_root().cloned()
                        && fs::validate_file_name(&name).is_ok()
                    {
                        let target = Path::new(&root.path).join(&name);
                        if std::fs::OpenOptions::new().create_new(true).write(true).open(&target).is_ok() {
                            apply_workspace_intent(
                                this,
                                WorkspaceIntent::FileCreated {
                                    path: target.to_string_lossy().to_string(),
                                    root_id: root.id.clone(),
                                },
                                Some(w),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                }))),
        )
}

fn render_new_folder_prompt(win: &MarkPureWindow, parent: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let parent_dir = parent.to_string();
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("workspace.new_folder", "New Folder").to_string()))
        .child(Input::new(&win.modal_query_input))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("nd-cancel").secondary().label(win.tr("action.cancel", "Cancel").to_string()).on_click(cx.listener(|this, _, _, cx| { this.active_modal = None; cx.notify(); })))
                .child(Button::new("nd-ok").primary().label(win.tr("dialog.create", "Create").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    let name = this.modal_query_input.read(cx).value().to_string();
                    this.active_modal = None;
                    if fs::validate_file_name(&name).is_ok() {
                        let target = Path::new(&parent_dir).join(&name);
                        if std::fs::create_dir_all(&target).is_ok() {
                            apply_workspace_intent(
                                this,
                                WorkspaceIntent::FolderCreated { path: target.to_string_lossy().to_string() },
                                Some(w),
                                cx,
                            );
                        }
                    }
                }))),
        )
}

fn render_rename_prompt(win: &MarkPureWindow, old_path: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let old_p = old_path.to_string();
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("workspace.rename", "Rename").to_string()))
        .child(Input::new(&win.modal_query_input))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("rn-cancel").secondary().label(win.tr("action.cancel", "Cancel").to_string()).on_click(cx.listener(|this, _, _, cx| { this.active_modal = None; cx.notify(); })))
                .child(Button::new("rn-ok").primary().label(win.tr("action.confirm", "Confirm").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    let name = this.modal_query_input.read(cx).value().to_string();
                    this.active_modal = None;
                    if fs::validate_file_name(&name).is_ok()
                        && let Some(parent) = Path::new(&old_p).parent()
                    {
                        let target = parent.join(&name);
                        if std::fs::rename(&old_p, &target).is_ok() {
                            apply_workspace_intent(
                                this,
                                WorkspaceIntent::Renamed {
                                    old: old_p.clone(),
                                    new: target.to_string_lossy().to_string(),
                                },
                                Some(w),
                                cx,
                            );
                        }
                    }
                }))),
        )
}

fn render_unsaved_dialog(win: &MarkPureWindow, tid: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let id1 = tid.to_string();
    let id2 = tid.to_string();
    let tab_name = win
        .manager
        .tabs
        .iter()
        .find(|t| t.id == tid)
        .map(|t| t.document.file_name().to_string())
        .unwrap_or_else(|| win.tr("tab.untitled", "Untitled").to_string());
    let msg = win.tr_fmt("dialog.unsaved_message", "\"{name}\" has unsaved changes. Save before closing?", &[("name", &tab_name)]);
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("dialog.unsaved_title", "Save changes before closing?").to_string()))
        .child(div().text_xs().text_color(rgba_to_hsla(win.cached_resolved_theme.text_secondary)).child(msg))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("uc-cancel").secondary().label(win.tr("action.cancel", "Cancel").to_string()).on_click(cx.listener(|this, _, _w, cx| { this.active_modal = None; cx.notify(); })))
                .child(Button::new("uc-disc").danger().label(win.tr("dialog.discard", "Don't Save").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    this.active_modal = None;
                    this.manager.close_tab(&id2);
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                })))
                .child(Button::new("uc-save").primary().label(win.tr("dialog.save_and_close", "Save & Close").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    this.active_modal = None;
                    save_active_tab(this, false, now_ms());
                    this.manager.close_tab(&id1);
                    this.sync_source_editor_from_tab(w, cx);
                    this.save_session_tabs();
                    cx.notify();
                }))),
        )
}

fn render_conflict_dialog(win: &MarkPureWindow, tid: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let id_reload = tid.to_string();
    let tab_name = win
        .manager
        .tabs
        .iter()
        .find(|t| t.id == tid)
        .map(|t| t.document.file_name().to_string())
        .unwrap_or_default();
    let msg = win.tr_fmt("dialog.file_changed_message", "{name} was modified externally. Reload?", &[("name", &tab_name)]);
    v_flex()
        .gap_3()
        .child(div().text_sm().child(win.tr("dialog.file_changed_title", "File Modified Externally").to_string()))
        .child(div().text_xs().text_color(rgba_to_hsla(win.cached_resolved_theme.text_secondary)).child(msg))
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(Button::new("cf-keep").secondary().label(win.tr("dialog.keep_mine", "Keep Mine").to_string()).on_click(cx.listener(|this, _, _w, cx| { this.active_modal = None; cx.notify(); })))
                .child(Button::new("cf-reload").primary().label(win.tr("dialog.reload", "Reload").to_string()).on_click(cx.listener(move |this, _, w, cx| {
                    this.active_modal = None;
                    if let Some(t) = this.manager.tabs.iter_mut().find(|t| t.id == id_reload) {
                        let _ = t.reload_from_disk(now_ms());
                    }
                    this.sync_source_editor_from_tab(w, cx);
                    cx.notify();
                }))),
        )
}

fn render_diagram_zoom(win: &MarkPureWindow, src: &str, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = win.cached_resolved_theme.clone();
    let src_canvas = src.to_string();
    let src_svg = src.to_string();
    let scale = win.diagram_zoom_scale.clamp(0.6, 2.2);
    let ui_fam = default_ui_font().to_string();
    let mono_fam = win.config.editor.font_family.clone();
    let base_sz = (win.config.editor.font_size as f32) * scale;

    let preview = canvas(
        move |_b, _w, _cx| {},
        move |bounds, _, window, cx| {
            let mut m = GpuiMeasurer {
                window,
                ui_family: ui_fam.clone(),
                mono_family: mono_fam.clone(),
            };
            let diag = layout_mermaid(&src_canvas, (pf(bounds.size.width) - 32.0).max(260.0), base_sz, &t, &mut m);
            let ox = pf(bounds.origin.x) + ((pf(bounds.size.width) - diag.width) * 0.5).max(12.0);
            let oy = pf(bounds.origin.y) + ((pf(bounds.size.height) - diag.height) * 0.5).max(12.0);
            paint_display_items_standalone(&diag.items, ox, oy, &ui_fam, &mono_fam, window, cx);
        },
    )
    .w_full()
    .h(px(340.0));

    let t_ref = &win.cached_resolved_theme;
    v_flex()
        .gap_2p5()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(div().text_sm().child(win.tr("dialog.diagram_preview", "Mermaid Vector Preview").to_string()))
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(Button::new("dz-out").secondary().compact().label("−").on_click(cx.listener(|this, _, _, cx| { this.diagram_zoom_scale = (this.diagram_zoom_scale - 0.15).max(0.6); cx.notify(); })))
                        .child(div().text_xs().text_color(rgba_to_hsla(t_ref.text_secondary)).child(format!("{}%", (scale * 100.0).round() as i32)))
                        .child(Button::new("dz-in").secondary().compact().label("+").on_click(cx.listener(|this, _, _, cx| { this.diagram_zoom_scale = (this.diagram_zoom_scale + 0.15).min(2.2); cx.notify(); })))
                        .child(Button::new("dz-svg").secondary().compact().label(win.tr("dialog.copy_svg", "Copy SVG").to_string()).on_click(cx.listener(move |this, _, window, cx| {
                            let mut m = GpuiMeasurer { window, ui_family: default_ui_font().into(), mono_family: this.config.editor.font_family.clone() };
                            let diag = layout_mermaid(&src_svg, 720.0, 14.0, &this.cached_resolved_theme, &mut m);
                            let svg = diagram_to_svg(&diag, Some(this.cached_resolved_theme.bg));
                            cx.write_to_clipboard(ClipboardItem::new_string(svg));
                            this.status_message = Some(this.tr("status.copied_svg", "Copied SVG").to_string());
                            cx.notify();
                        })))
                        .child(mini_icon_btn("dz-close", "x", win.tr("common.close", "Close"), false, t_ref, cx.listener(|this, _, _, cx| { this.active_modal = None; cx.notify(); }))),
                ),
        )
        .child(
            div()
                .rounded_lg()
                .bg(rgba_to_hsla(t_ref.bg_secondary.with_alpha(0.55)))
                .border_1()
                .border_color(rgba_to_hsla(t_ref.border))
                .child(preview),
        )
        .child(
            div()
                .p_2p5()
                .rounded_md()
                .bg(rgba_to_hsla(t_ref.code_block_bg))
                .border_1()
                .border_color(rgba_to_hsla(t_ref.border))
                .text_xs()
                .text_color(rgba_to_hsla(t_ref.text_secondary))
                .child(src.to_string()),
        )
}
