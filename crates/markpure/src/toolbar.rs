//! 顶部主栏、胶囊形多标签栏（含右键菜单与新建按钮）及全 Lucide SVG 格式工具栏。

use crate::actions::{
    EditFind, EditUndo, EditRedo, FileNew, FileOpen, FileSave, OpenCommandPalette, OpenSettings,
    SearchWorkspace,
};
use crate::commands_exec::{execute_app_command, open_modal_with_focus, tear_off_tab_into_new_window};
use crate::i18n_helpers::view_mode_label;
use crate::state::{EditorPopup, InspectorTab, MarkPureWindow, ModalKind, now_ms};
use crate::theme_bridge::{contrast_fg, mix_rgba, rgba_to_hsla};
use crate::ui_chrome::{icon_btn, mini_icon_btn, svg_icon, tb_divider};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled, Window,
    component::h_flex,
    div, px,
};
use gpui_kit::TestSupportExt as _;

use mp_editor::{
    AppCommand, BlockTemplate, LinePrefixKind, TabSession, ViewMode, insert_block_template, toggle_heading,
    toggle_inline_wrap, toggle_line_prefix,
};

pub fn render_header_bar(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let mode = win.view_mode();
    let insp = win.inspector_tab;

    let left = h_flex()
        .gap_0p5()
        .items_center()
        .child(icon_btn(
            "tb-sb",
            "panel-left",
            win.tr("toolbar.sidebar", "Toggle Sidebar"),
            win.show_sidebar,
            t,
            cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleSidebar, win, cx)),
        ))
        .child(tb_divider(t))
        .child(icon_btn(
            "tb-new",
            "file-plus",
            win.tr("toolbar.new_file", "New File"),
            false,
            t,
            |_, w, cx| w.dispatch_action(Box::new(FileNew), cx),
        ))
        .child(icon_btn(
            "tb-open",
            "folder-open",
            win.tr("toolbar.open_file", "Open File"),
            false,
            t,
            |_, w, cx| w.dispatch_action(Box::new(FileOpen), cx),
        ))
        .child(icon_btn(
            "tb-save",
            "save",
            win.tr("toolbar.save_file", "Save"),
            false,
            t,
            |_, w, cx| w.dispatch_action(Box::new(FileSave), cx),
        ));

    // 中央模式分段切换器
    let mode_items = [
        (ViewMode::Wysiwyg, "tb-wys", "eye", view_mode_label(&win.translations, ViewMode::Wysiwyg)),
        (ViewMode::Source, "tb-src", "code-xml", view_mode_label(&win.translations, ViewMode::Source)),
        (ViewMode::Split, "tb-spl", "columns-2", view_mode_label(&win.translations, ViewMode::Split)),
    ];
    let mut mode_seg = h_flex()
        .p_0p5()
        .gap_0p5()
        .rounded_lg()
        .bg(rgba_to_hsla(t.bg))
        .border_1()
        .border_color(rgba_to_hsla(t.border));
    for (target_mode, id, icon_name, lbl) in mode_items {
        let act = mode == target_mode;
        let fg = if act { contrast_fg(t.accent) } else { t.text_secondary };
        let hover_bg = rgba_to_hsla(mix_rgba(t.text, t.bg, 0.08));
        mode_seg = mode_seg.child(
            h_flex()
                .id(id)
                .px_2()
                .py_0p5()
                .gap_1()
                .items_center()
                .rounded_md()
                .cursor_pointer()
                .text_xs()
                .bg(if act { rgba_to_hsla(t.accent) } else { gpui_kit::transparent_black() })
                .text_color(rgba_to_hsla(fg))
                .hover(move |s| if act { s } else { s.bg(hover_bg) })
                .child(svg_icon(icon_name, 13.0, rgba_to_hsla(fg)))
                .child(lbl.to_string())
                .on_click(cx.listener(move |w, _, win, cx| {
                    if let Some(tab) = w.manager.active_tab_mut() {
                        tab.view_mode = target_mode;
                    }
                    w.sync_source_editor_from_tab(win, cx);
                    cx.notify();
                })),
        );
    }

    let right = h_flex()
        .gap_0p5()
        .items_center()
        .child(icon_btn(
            "tb-out",
            "list-tree",
            win.tr("toolbar.outline", "Outline"),
            insp == Some(InspectorTab::Outline),
            t,
            cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleOutline, win, cx)),
        ))
        .child(icon_btn(
            "tb-tags",
            "tags",
            win.tr("toolbar.tags", "Tags"),
            insp == Some(InspectorTab::Tags),
            t,
            cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleTags, win, cx)),
        ))
        .child(icon_btn(
            "tb-bl",
            "link-2",
            win.tr("toolbar.backlinks", "Backlinks"),
            insp == Some(InspectorTab::Backlinks),
            t,
            cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleBacklinks, win, cx)),
        ))
        .child(icon_btn(
            "tb-undo-tree",
            "git-branch",
            win.tr("toolbar.undo_tree", "Undo Tree"),
            insp == Some(InspectorTab::UndoTree),
            t,
            cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleUndoTree, win, cx)),
        ))
        .child(icon_btn(
            "tb-ws",
            "search",
            win.tr("toolbar.search_workspace", "Search in Workspace"),
            insp == Some(InspectorTab::Search),
            t,
            |_, w, cx| w.dispatch_action(Box::new(SearchWorkspace), cx),
        ))
        .child(tb_divider(t))
        .child(icon_btn(
            "tb-cmd",
            "command",
            win.tr("toolbar.command_palette", "Command Palette"),
            false,
            t,
            |_, w, cx| w.dispatch_action(Box::new(OpenCommandPalette), cx),
        ))
        .child(icon_btn(
            "tb-set",
            "settings",
            win.tr("toolbar.settings", "Settings"),
            false,
            t,
            |_, w, cx| w.dispatch_action(Box::new(OpenSettings), cx),
        ));

    h_flex()
        .h(px(38.0))
        .px_2p5()
        .items_center()
        .justify_between()
        .bg(rgba_to_hsla(t.bg_secondary))
        .border_b_1()
        .border_color(rgba_to_hsla(t.border))
        .child(left)
        .child(mode_seg)
        .child(right)
}

pub fn render_tab_bar(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    let active_id = win.manager.active_tab_id.clone();
    let untitled_lbl = win.tr("tab.untitled", "Untitled");
    let tear_tip = win.tr("tab.tear_off", "Open in New Window").to_string();
    let close_tip = win.tr("tab.close", "Close Tab").to_string();
    let hover_pill = rgba_to_hsla(mix_rgba(t.text, t.bg_tab_inactive, 0.08));

    let mut strip = h_flex().id("tab-strip").test_support().flex_1().gap_1().items_center().overflow_x_scroll();
    for tab in &win.manager.tabs {
        let is_act = active_id.as_deref() == Some(tab.id.as_str());
        let tid_act = tab.id.clone();
        let tid_mid = tab.id.clone();
        let tid_ctx = tab.id.clone();
        let tid_pop = tab.id.clone();
        let tid_cls = tab.id.clone();

        let title = if tab.document.path().is_none() {
            untitled_lbl.to_string()
        } else {
            tab.document.file_name().to_string()
        };
        let is_dirty = tab.document.is_dirty();
        let pill_bg = rgba_to_hsla(if is_act { t.bg_tab_active } else { t.bg_tab_inactive });
        let pill_border = rgba_to_hsla(if is_act { t.border } else { t.bg_secondary });
        let pill_fg = rgba_to_hsla(if is_act { t.text } else { t.text_secondary });

        let mut pill = h_flex()
            .id(SharedString::from(format!("tab-{}", tab.id)))
            .test_support()
            .px_2p5()
            .py_1()
            .gap_1p5()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(pill_border)
            .bg(pill_bg)
            .text_color(pill_fg)
            .text_xs()
            .cursor_pointer()
            .hover(move |s| if is_act { s } else { s.bg(hover_pill) });

        if is_dirty {
            pill = pill.child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgba_to_hsla(t.accent)),
            );
        }
        pill = pill
            .child(div().max_w(px(170.0)).truncate().child(title))
            .child(
                div()
                    .id(SharedString::from(format!("tab-pop-{}", tab.id)))
                    .test_support()
                    .p_0p5()
                    .rounded_full()
                    .hover(move |s| s.bg(hover_pill))
                    .child(svg_icon("external-link", 11.5, rgba_to_hsla(t.text_secondary)))
                    .on_click(cx.listener(move |this, _, _w, cx| {
                        tear_off_tab_into_new_window(this, tid_pop.clone(), cx);
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("tab-cls-{}", tab.id)))
                    .test_support()
                    .p_0p5()
                    .rounded_full()
                    .hover(move |s| s.bg(hover_pill))
                    .child(svg_icon("x", 11.5, rgba_to_hsla(t.text_secondary)))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        close_tab_checked(this, &tid_cls, w, cx);
                    })),
            )
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _: &MouseDownEvent, w, cx| {
                close_tab_checked(this, &tid_mid, w, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                this.popup_menu = Some(EditorPopup::TabContextMenu {
                    tab_id: tid_ctx.clone(),
                    pos: ev.position,
                });
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, w, cx| {
                this.manager.activate(&tid_act);
                this.sync_source_editor_from_tab(w, cx);
                this.refresh_spellcheck();
                cx.notify();
            }));

        let _ = (&tear_tip, &close_tip);
        strip = strip.child(pill);
    }

    strip = strip.child(mini_icon_btn(
        "tab-new-btn",
        "plus",
        win.tr("action.new_tab", "New Tab"),
        false,
        t,
        |_, w, cx| w.dispatch_action(Box::new(FileNew), cx),
    ));

    h_flex()
        .h(px(36.0))
        .px_2p5()
        .gap_1()
        .items_center()
        .bg(rgba_to_hsla(t.bg_secondary))
        .border_b_1()
        .border_color(rgba_to_hsla(t.border))
        .child(strip)
}

pub fn render_format_toolbar(win: &MarkPureWindow, cx: &mut Context<MarkPureWindow>) -> impl IntoElement {
    let t = &win.cached_resolved_theme;
    h_flex()
        .id("format-toolbar").test_support()
        .h(px(34.0))
        .px_2p5()
        .gap_0p5()
        .items_center()
        .overflow_x_scroll()
        .bg(rgba_to_hsla(t.bg_secondary))
        .border_b_1()
        .border_color(rgba_to_hsla(t.border))
        .child(icon_btn("ft-h1", "heading-1", win.tr("toolbar.heading1", "Heading 1"), false, t, cx.listener(|w, _, win, cx| { format_heading_from_toolbar(w, win, cx, 1); cx.notify(); })))
        .child(icon_btn("ft-h2", "heading-2", win.tr("toolbar.heading2", "Heading 2"), false, t, cx.listener(|w, _, win, cx| { format_heading_from_toolbar(w, win, cx, 2); cx.notify(); })))
        .child(icon_btn("ft-h3", "heading-3", win.tr("toolbar.heading3", "Heading 3"), false, t, cx.listener(|w, _, win, cx| { format_heading_from_toolbar(w, win, cx, 3); cx.notify(); })))
        .child(tb_divider(t))
        .child(icon_btn("ft-b", "bold", win.tr("toolbar.bold", "Bold"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "**"); cx.notify(); })))
        .child(icon_btn("ft-i", "italic", win.tr("toolbar.italic", "Italic"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "*"); cx.notify(); })))
        .child(icon_btn("ft-s", "strikethrough", win.tr("toolbar.strikethrough", "Strikethrough"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "~~"); cx.notify(); })))
        .child(icon_btn("ft-c", "code", win.tr("toolbar.inline_code", "Inline Code"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "`"); cx.notify(); })))
        .child(icon_btn("ft-hl", "highlighter", win.tr("toolbar.highlight", "Highlight"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "=="); cx.notify(); })))
        .child(icon_btn("ft-sup", "superscript", win.tr("toolbar.superscript", "Superscript"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "^"); cx.notify(); })))
        .child(icon_btn("ft-sub", "subscript", win.tr("toolbar.subscript", "Subscript"), false, t, cx.listener(|w, _, win, cx| { apply_inline_from_toolbar(w, win, cx, "~"); cx.notify(); })))
        .child(tb_divider(t))
        .child(icon_btn("ft-cb", "file-code", win.tr("toolbar.code_block", "Code Block"), false, t, cx.listener(|w, _, win, cx| { insert_block_from_toolbar(w, win, cx, BlockTemplate::CodeBlock); cx.notify(); })))
        .child(icon_btn("ft-qt", "quote", win.tr("toolbar.blockquote", "Blockquote"), false, t, cx.listener(|w, _, win, cx| { toggle_list_from_toolbar(w, win, cx, LinePrefixKind::Blockquote); cx.notify(); })))
        .child(tb_divider(t))
        .child(icon_btn("ft-ul", "list", win.tr("toolbar.bullet_list", "Bullet List"), false, t, cx.listener(|w, _, win, cx| { toggle_list_from_toolbar(w, win, cx, LinePrefixKind::Bullet); cx.notify(); })))
        .child(icon_btn("ft-ol", "list-ordered", win.tr("toolbar.ordered_list", "Ordered List"), false, t, cx.listener(|w, _, win, cx| { toggle_list_from_toolbar(w, win, cx, LinePrefixKind::Ordered); cx.notify(); })))
        .child(icon_btn("ft-tl", "list-todo", win.tr("toolbar.task_list", "Task List"), false, t, cx.listener(|w, _, win, cx| { toggle_list_from_toolbar(w, win, cx, LinePrefixKind::Task); cx.notify(); })))
        .child(tb_divider(t))
        .child(icon_btn("ft-tbl", "table", win.tr("toolbar.insert_table", "Insert Table"), false, t, cx.listener(|w, _, win, cx| { insert_block_from_toolbar(w, win, cx, BlockTemplate::Table3x3); cx.notify(); })))
        // 插入图片：自己的提示弹窗，插进去的是 `![替代文字](地址)`。回归：此前打开的是
        // 「插入链接」弹窗，点「插入」得到的是一个链接。
        .child(icon_btn("ft-img", "image", win.tr("toolbar.insert_image", "Insert Image"), false, t, cx.listener(|w, _, win, cx| {
            open_modal_with_focus(w, ModalKind::ImagePrompt, win, cx);
        })))
        .child(icon_btn("ft-hr", "minus", win.tr("toolbar.horizontal_rule", "Horizontal Rule"), false, t, cx.listener(|w, _, win, cx| { insert_block_from_toolbar(w, win, cx, BlockTemplate::HorizontalRule); cx.notify(); })))
        .child(tb_divider(t))
        .child(icon_btn("ft-undo", "undo-2", win.tr("action.undo", "Undo"), false, t, |_, w, cx| w.dispatch_action(Box::new(EditUndo), cx)))
        .child(icon_btn("ft-redo", "redo-2", win.tr("action.redo", "Redo"), false, t, |_, w, cx| w.dispatch_action(Box::new(EditRedo), cx)))
        .child(icon_btn("ft-find", "search", win.tr("toolbar.find_replace", "Find & Replace"), win.find_open, t, |_, w, cx| w.dispatch_action(Box::new(EditFind), cx)))
        .child(tb_divider(t))
        .child(icon_btn("ft-focus", "eye", win.tr("toolbar.focus_mode", "Focus Mode"), win.focus_mode, t, cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleFocusMode, win, cx))))
        .child(icon_btn("ft-zen", "maximize-2", win.tr("toolbar.zen_mode", "Zen Mode"), win.zen_mode, t, cx.listener(|w, _, win, cx| execute_app_command(w, AppCommand::ViewToggleZenMode, win, cx))))
}

/// 对「当前选区」施加一次编辑的统一入口，格式工具栏、选区浮动条、插入链接 / 图片的
/// 提示弹窗共用：
///
/// 1. 源码区持有焦点时，文档的选区先跟上源码里的选区（源码模式 / 分屏左半里刚用过
///    源码区时，按钮要作用在用户看得见的位置。回归：加粗落在进入源码模式之前的位置）；
/// 2. 记下动手前的选区：撤销时光标回到这里，刚格式化的那段文字重新选中；
/// 3. 改完后，单栏源码模式把结果整份写回源码区（连同选区）。回归：源码模式里点
///    「加粗」，文档改了，源码区还停在改动前的文字上。
///
/// 分屏时渲染前会自己补同步（`sync_split_source`），所以只管单栏源码模式。
pub fn edit_selection(
    win: &mut MarkPureWindow,
    window: &mut Window,
    cx: &mut Context<MarkPureWindow>,
    edit: impl FnOnce(&mut TabSession),
) {
    win.sync_selection_from_source(window, cx);
    if let Some(tab) = win.manager.active_tab_mut() {
        tab.note_selection_before_edit();
        edit(tab);
    }
    if win.view_mode() == ViewMode::Source {
        win.sync_source_editor_from_tab(window, cx);
    }
    win.caret_seen = None;
    cx.notify();
}

/// 格式工具栏的四个入口。
pub fn format_heading_from_toolbar(win: &mut MarkPureWindow, window: &mut Window, cx: &mut Context<MarkPureWindow>, lvl: u8) {
    edit_selection(win, window, cx, |tab| toggle_heading(tab, lvl, now_ms()));
}

pub fn apply_inline_from_toolbar(win: &mut MarkPureWindow, window: &mut Window, cx: &mut Context<MarkPureWindow>, marker: &str) {
    edit_selection(win, window, cx, |tab| toggle_inline_wrap(tab, marker, now_ms()));
}

pub fn toggle_list_from_toolbar(win: &mut MarkPureWindow, window: &mut Window, cx: &mut Context<MarkPureWindow>, kind: LinePrefixKind) {
    edit_selection(win, window, cx, |tab| toggle_line_prefix(tab, kind, now_ms()));
}

pub fn insert_block_from_toolbar(win: &mut MarkPureWindow, window: &mut Window, cx: &mut Context<MarkPureWindow>, tpl: BlockTemplate) {
    edit_selection(win, window, cx, |tab| insert_block_template(tab, tpl, now_ms()));
}

pub fn close_tab_checked(
    win: &mut MarkPureWindow,
    tab_id: &str,
    w: &mut gpui_kit::Window,
    cx: &mut Context<MarkPureWindow>,
) {
    let dirty = win
        .manager
        .tabs
        .iter()
        .find(|x| x.id == tab_id)
        .is_some_and(|x| x.document.is_dirty());
    if dirty {
        win.active_modal = Some(ModalKind::UnsavedClose(tab_id.to_string()));
    } else {
        win.manager.close_tab(tab_id);
        win.sync_source_editor_from_tab(w, cx);
        win.save_session_tabs();
    }
    cx.notify();
}
