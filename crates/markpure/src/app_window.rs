//! MarkPure 主窗口视图渲染：顶部主栏、胶囊标签栏、SVG 格式工具栏、可拖拽三栏工作区、状态栏、全局右键菜单与键盘/轮询循环。

use crate::popup_state::popup_still_valid;
use crate::command_registry::register_join_actions;
use crate::commands_exec::{
    execute_app_command, open_path_in_manager, save_active_tab,
};
use crate::editor_pane::render_editor_pane;
use crate::ime_and_popups::render_global_context_menu;
use crate::modals::render_active_modal;
use crate::panels_left::render_left_sidebar;
use crate::panels_right::render_right_inspector;
use crate::state::{DividerKind, EditorPopup, MarkPureWindow, ModalKind, now_ms};
use crate::status_bar::render_status_bar;
use crate::theme_bridge::rgba_to_hsla;
use crate::toolbar::{render_format_toolbar, render_header_bar, render_tab_bar};
use crate::wysiwyg_canvas::pf;
use gpui_kit::{
    Context, Focusable, InteractiveElement as _, KeyDownEvent, MouseButton,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Render, Styled, Window,
    component::h_flex,
    div,
};

use mp_editor::{
    AppCommand, ViewMode, apply_quick_insert, backspace, complete_wikilink, delete_forward, insert_inline_text,
    search_commands, search_quick_insert, smart_enter, smart_tab, wikilink_candidates,
};
use mp_vim::VimKey;
use std::path::Path;
use std::time::Duration;

impl Focusable for MarkPureWindow {
    fn focus_handle(&self, _cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.focus_handle.clone()
    }
}

impl MarkPureWindow {
    pub fn start_background_loop(&self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut ticks = 0u64;
            loop {
                cx.background_executor().timer(Duration::from_millis(600)).await;
                ticks += 1;
                let ok = this.update(cx, |win, cx| {
                    win.poll_background_events(cx);
                    let auto_secs = win.config.editor.auto_save_interval;
                    if auto_secs > 0 && ticks.is_multiple_of((auto_secs as u64 * 1000 / 600).max(2)) {
                        let dirty_with_path = win
                            .manager
                            .active_tab()
                            .is_some_and(|t| t.document.is_dirty() && t.document.path().is_some());
                        if dirty_with_path {
                            save_active_tab(win, false, now_ms());
                            cx.notify();
                        }
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_modal_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(modal) = self.active_modal.clone() else { return false; };
        if key == "escape" {
            self.active_modal = None;
            cx.notify();
            return true;
        }
        match (modal, crate::picker::PickerKey::from_key(key)) {
            (ModalKind::CommandPalette, pk @ (crate::picker::PickerKey::Down | crate::picker::PickerKey::Up | crate::picker::PickerKey::Activate)) => {
                let q = self.modal_query_input.read(cx).value().to_string();
                let nav = crate::picker::PickerNav::new(search_commands(&q, &self.translations).len(), self.modal_selected_idx);
                self.apply_picker_key(nav, pk, |this, idx, window, cx| {
                    let q = this.modal_query_input.read(cx).value().to_string();
                    let res = search_commands(&q, &this.translations);
                    if let Some((desc, _)) = res.get(idx) {
                        let cmd = desc.cmd;
                        this.active_modal = None;
                        execute_app_command(this, cmd, window, cx);
                    }
                }, window, cx);
                true
            }
            (ModalKind::QuickSwitcher, pk @ (crate::picker::PickerKey::Down | crate::picker::PickerKey::Up | crate::picker::PickerKey::Activate)) => {
                let q = self.modal_query_input.read(cx).value().to_string();
                let nav = crate::picker::PickerNav::new(self.hub.quick_switcher(&q, &self.config.recent_files).len(), self.modal_selected_idx);
                self.apply_picker_key(nav, pk, |this, idx, window, cx| {
                    let q = this.modal_query_input.read(cx).value().to_string();
                    let files = this.hub.quick_switcher(&q, &this.config.recent_files);
                    if let Some(p) = files.get(idx) {
                        let p_clone = p.clone();
                        this.active_modal = None;
                        open_path_in_manager(this, Path::new(&p_clone), window, cx);
                        cx.notify();
                    }
                }, window, cx);
                true
            }
            // 提示类弹窗（插入链接 / 图片、新建、重命名）：回车即「确定」。回归：按回车
            // 没有反应，只能去点按钮。
            (modal, crate::picker::PickerKey::Activate) if crate::modals_prompts::is_prompt(&modal) => {
                self.confirm_active_prompt(window, cx);
                true
            }
            _ => false,
        }
    }

    /// 选择器按键的统一落地：Down/Up 移动并 notify，Activate 交给调用方的激活闭包。
    fn apply_picker_key(
        &mut self,
        nav: crate::picker::PickerNav,
        pk: crate::picker::PickerKey,
        activate: impl FnOnce(&mut Self, usize, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match pk {
            crate::picker::PickerKey::Down => { self.modal_selected_idx = nav.next().selected; cx.notify(); }
            crate::picker::PickerKey::Up => { self.modal_selected_idx = nav.prev().selected; cx.notify(); }
            crate::picker::PickerKey::Activate => {
                if let Some(idx) = nav.activate() {
                    activate(self, idx, window, cx);
                }
            }
            _ => {}
        }
    }

    /// 光标已经离开触发文字的补全弹层作废（方向键挪走、撤销、没有匹配项时回车
    /// 换行……）。回归：弹层不收起，之后按回车把触发位置到光标之间的内容整段删掉
    /// 换成模板。
    fn close_stale_popup(&mut self) {
        let stale = self
            .popup_menu
            .as_ref()
            .is_some_and(|pop| self.manager.active_tab().is_some_and(|tab| !popup_still_valid(tab, pop)));
        if stale {
            self.popup_menu = None;
        }
    }

    fn handle_popup_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        self.close_stale_popup();
        let Some(pop) = self.popup_menu.clone() else { return false; };
        match pop {
            EditorPopup::QuickInsert { trigger_char, query } => {
                let items = search_quick_insert(&query);
                let n = items.len().min(14);
                match key {
                    "down" if n > 0 => {
                        self.popup_selected_idx = (self.popup_selected_idx + 1) % n;
                        cx.notify();
                        true
                    }
                    "up" if n > 0 => {
                        self.popup_selected_idx = (self.popup_selected_idx + n - 1) % n;
                        cx.notify();
                        true
                    }
                    "enter" | "return" if n > 0 => {
                        let item = items[self.popup_selected_idx.min(n - 1)];
                        if let Some(tb) = self.manager.active_tab_mut() {
                            apply_quick_insert(tb, item.id, Some(trigger_char), now_ms());
                        }
                        self.popup_menu = None;
                        self.popup_selected_idx = 0;
                        cx.notify();
                        true
                    }
                    "backspace" => {
                        if let Some(EditorPopup::QuickInsert { query: q, .. }) = &mut self.popup_menu
                            && q.pop().is_none() {
                                self.popup_menu = None;
                            }
                        false
                    }
                    _ => false,
                }
            }
            EditorPopup::WikiLink { trigger_char, query } => {
                let cands = wikilink_candidates(&self.hub.all_files, &query);
                let n = cands.len().min(12);
                match key {
                    "down" if n > 0 => {
                        self.popup_selected_idx = (self.popup_selected_idx + 1) % n;
                        cx.notify();
                        true
                    }
                    "up" if n > 0 => {
                        self.popup_selected_idx = (self.popup_selected_idx + n - 1) % n;
                        cx.notify();
                        true
                    }
                    "enter" | "return" if n > 0 => {
                        let stem = cands[self.popup_selected_idx.min(n - 1)].0.clone();
                        if let Some(tb) = self.manager.active_tab_mut() {
                            complete_wikilink(tb, trigger_char, &stem, now_ms());
                        }
                        self.popup_menu = None;
                        self.popup_selected_idx = 0;
                        cx.notify();
                        true
                    }
                    "backspace" => {
                        if let Some(EditorPopup::WikiLink { query: q, .. }) = &mut self.popup_menu
                            && q.pop().is_none() {
                                self.popup_menu = None;
                            }
                        false
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if self.active_modal.is_some() {
            let _ = self.handle_modal_key(key, window, cx);
            return;
        }
        if key == "escape" && self.popup_menu.is_some() {
            self.popup_menu = None;
            cx.notify();
            return;
        }

        if !self.focus_handle.is_focused(window) {
            return;
        }
        // 源码模式与预览不接受这里的按键（源码区有自己的编辑器，预览只读）；
        // 分屏右半就是所见即所得，照常编辑。回归：此前分屏右半敲字没有反应。
        if !matches!(self.view_mode(), ViewMode::Wysiwyg | ViewMode::Split) {
            return;
        }

        // 记下动手前的选区：这一下按键如果改了文档，撤销时光标回到这里。
        if let Some(tab) = self.manager.active_tab_mut() {
            tab.note_selection_before_edit();
        }
        if self.popup_menu.is_some() && self.handle_popup_key(key, cx) {
            return;
        }

        // Vim 模式状态机优先分派
        if self.config.vim_mode
            && let Some(vkey) = gpui_key_to_vim(ev) {
                let ts = now_ms();
                if let Some(tab) = self.manager.active_tab_mut() {
                    let out = tab.dispatch_vim_key(vkey, true, ts);
                    if let Some(ex) = out.ex_cmd {
                        match ex {
                            mp_vim::ExCmd::Write => save_active_tab(self, false, ts),
                            mp_vim::ExCmd::Quit { .. } => execute_app_command(self, AppCommand::FileCloseTab, window, cx),
                            mp_vim::ExCmd::WriteQuit => {
                                save_active_tab(self, false, ts);
                                execute_app_command(self, AppCommand::FileCloseTab, window, cx);
                            }
                            mp_vim::ExCmd::Reload => {
                                let p_opt = self.manager.active_tab().and_then(|t| t.document.path().cloned());
                                if let Some(p) = p_opt {
                                    open_path_in_manager(self, &p, window, cx);
                                }
                            }
                            mp_vim::ExCmd::Edit { path } => open_path_in_manager(self, Path::new(&path), window, cx),
                            mp_vim::ExCmd::Buffer { index } => {
                                if let Some(tid) = self.manager.tabs.get(index).map(|t| t.id.clone()) {
                                    self.manager.activate(&tid);
                                }
                            }
                        }
                    }
                    if out.handled {
                        cx.notify();
                        return;
                    }
                }
            }

        // Cmd/Ctrl、Option/Alt 加方向键：行首行尾、文首文尾、按词移动。
        if mods.platform || mods.control || mods.alt {
            crate::caret_nav::jump_keys(self, key, *mods, cx);
            return;
        }

        let ts = now_ms();
        let tab_sz = self.config.editor.tab_size;
        let soft_tabs = self.config.editor.soft_tabs;
        // 一级缩进的文本：代码块里回车沿用缩进时用。
        let indent_unit = if soft_tabs { " ".repeat(tab_sz.max(2) as usize) } else { "\t".to_string() };
        match key {
            "backspace" => {
                if let Some(tab) = self.manager.active_tab_mut() {
                    backspace(tab, true, ts);
                }
            }
            "delete" => {
                if let Some(tab) = self.manager.active_tab_mut() {
                    delete_forward(tab, ts);
                }
            }
            "enter" | "return" => {
                if let Some(tab) = self.manager.active_tab_mut() {
                    smart_enter(tab, &indent_unit, ts);
                }
            }
            "tab" => {
                if let Some(tab) = self.manager.active_tab_mut() {
                    smart_tab(tab, mods.shift, soft_tabs, tab_sz, ts);
                }
            }
            "left" | "right" | "up" | "down" | "home" | "end" => {
                // ↑/↓ 沿排版后的屏幕行走；其余维持源码语义。
                if matches!(key, "up" | "down") && let Some(tab) = self.manager.active_tab_mut() {
                    let dir = if key == "up" { crate::caret_nav::VisualDir::Up } else { crate::caret_nav::VisualDir::Down };
                    if mods.shift {
                        crate::caret_nav::move_caret_visual_extend(tab, dir, &self.laid_doc);
                    } else {
                        crate::caret_nav::move_caret_visual(tab, dir, &self.laid_doc);
                    }
                } else if let Some(tab) = self.manager.active_tab_mut() {
                    crate::caret_nav::move_caret_source(tab, key, mods.shift);
                }
            }
            _ => {
                if let Some(ch) = ev.keystroke.key_char.as_deref().filter(|s| !s.is_empty())
                    && let Some(tab) = self.manager.active_tab_mut()
                {
                    let prev_head = tab.selection.primary_position().unwrap_or(0);
                    insert_inline_text(tab, ch, ts);
                    let new_head = tab.selection.primary_position().unwrap_or(prev_head);
                    if ch == "/" || ch == "@" {
                        self.popup_selected_idx = 0;
                        self.popup_menu = Some(EditorPopup::QuickInsert {
                            trigger_char: new_head.saturating_sub(1),
                            query: String::new(),
                        });
                    } else if ch == "[" && prev_head > 0 && tab.document.rope().char(prev_head - 1) == '[' {
                        self.popup_selected_idx = 0;
                        self.popup_menu = Some(EditorPopup::WikiLink {
                            trigger_char: prev_head - 1,
                            query: String::new(),
                        });
                    } else if let Some(EditorPopup::QuickInsert { query, .. }) = &mut self.popup_menu {
                        query.push_str(ch);
                        self.popup_selected_idx = 0;
                    } else if let Some(EditorPopup::WikiLink { query, .. }) = &mut self.popup_menu {
                        query.push_str(ch);
                        self.popup_selected_idx = 0;
                    }
                }
            }
        }
        // 这一键挪了光标（回车换行、Home / End……）：弹层随之作废。
        self.close_stale_popup();
        cx.notify();
    }
}

fn gpui_key_to_vim(ev: &KeyDownEvent) -> Option<VimKey> {
    if ev.keystroke.modifiers.control
        && let Some(c) = ev.keystroke.key.chars().next()
    {
        return Some(VimKey::Ctrl(c));
    }
    match ev.keystroke.key.as_str() {
        "escape" => Some(VimKey::Special(mp_vim::SpecialKey::Escape)),
        "enter" | "return" => Some(VimKey::Special(mp_vim::SpecialKey::Enter)),
        "backspace" => Some(VimKey::Special(mp_vim::SpecialKey::Backspace)),
        "left" => Some(VimKey::Special(mp_vim::SpecialKey::Left)),
        "right" => Some(VimKey::Special(mp_vim::SpecialKey::Right)),
        "up" => Some(VimKey::Special(mp_vim::SpecialKey::Up)),
        "down" => Some(VimKey::Special(mp_vim::SpecialKey::Down)),
        _ => ev.keystroke.key_char.as_deref().and_then(|s| s.chars().next()).map(VimKey::Char),
    }
}

impl Render for MarkPureWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        // 焦点兜底：窗口里没有任何元素持有焦点时（刚启动、或持有焦点的浮层刚被关
        // 掉），把焦点交给编辑区。没有焦点时按键分发不经过应用根节点，⌘F、⌘⇧P 这类
        // 全局快捷键全都没反应，直到用户先点一下编辑区。焦点停在一个这一帧不再绘制
        // 的输入框上（关掉的命令面板、离开的源码区）同样算没有焦点。
        let modal_input_focused = self.modal_query_input.read(cx).focus_handle(cx).is_focused(window);
        let source_pane_gone = !matches!(self.view_mode(), ViewMode::Source | ViewMode::Split)
            && self.source_editor.read(cx).focus_handle(cx).is_focused(window);
        if window.focused(cx).is_none()
            || (self.active_modal.is_none() && modal_input_focused)
            || source_pane_gone
        {
            self.focus_handle.focus(window, cx);
        }
        let t = self.cached_resolved_theme.clone();
        let wysiwyg_ctx = self.view_mode() == ViewMode::Wysiwyg && self.focus_handle.is_focused(window);
        // Vim 模式向键位上下文暴露 `vim_mode=true`：与 Vim 冲突的加速器
        // （如 Escape→清多光标）用 `vim_mode!=true` 让位给 Vim 状态机。
        let key_ctx = if self.config.vim_mode {
            if wysiwyg_ctx { "MarkPureWysiwyg vim_mode=true" } else { "MarkPure vim_mode=true" }
        } else if wysiwyg_ctx {
            "MarkPureWysiwyg"
        } else {
            "MarkPure"
        };
        let mut root = register_join_actions(
            div()
                .id("markpure-root")
                .key_context(key_ctx)
                .track_focus(&self.focus_handle)
                .size_full()
                .relative()
                .flex()
                .flex_col()
                .bg(rgba_to_hsla(t.bg))
                .text_color(rgba_to_hsla(t.text))
                .on_key_down(cx.listener(Self::handle_key_down))
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                    let Some(div_kind) = this.dragging_divider else { return; };
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.dragging_divider = None;
                        return;
                    }
                    let x = pf(ev.position.x);
                    let win_w = pf(window.viewport_size().width).max(640.0);
                    match div_kind {
                        DividerKind::LeftSidebar => {
                            this.sidebar_width = x.clamp(160.0, 420.0);
                        }
                        DividerKind::RightInspector => {
                            this.inspector_width = (win_w - x).clamp(200.0, 420.0);
                        }
                        DividerKind::SplitPane => {
                            let left_off = if this.show_sidebar && !this.zen_mode { this.sidebar_width } else { 0.0 };
                            let right_off = if this.inspector_tab.is_some() && !this.zen_mode { this.inspector_width } else { 0.0 };
                            let pane_w = (win_w - left_off - right_off).max(200.0);
                            let ratio = ((x - left_off) / pane_w).clamp(0.25, 0.75);
                            if let Some(tab) = this.manager.active_tab_mut() {
                                tab.split_ratio = ratio;
                            }
                        }
                    }
                    cx.notify();
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _w, cx| {
                    if this.dragging_divider.is_some() {
                        this.dragging_divider = None;
                        cx.notify();
                    }
                })),
            cx,
        );

        if !self.zen_mode {
            root = root.child(render_header_bar(self, cx));
            if self.show_tab_bar {
                root = root.child(render_tab_bar(self, cx));
            }
            if self.show_toolbar && !self.manager.tabs.is_empty() {
                root = root.child(render_format_toolbar(self, cx));
            }
        }

        let mut mid = h_flex().flex_1().w_full().overflow_hidden();
        if self.show_sidebar && !self.zen_mode {
            mid = mid.child(render_left_sidebar(self, window, cx));
        }
        mid = mid.child(render_editor_pane(self, window, cx));
        if let (Some(insp), false) = (self.inspector_tab, self.zen_mode) {
            mid = mid.child(render_right_inspector(self, insp, window, cx));
        }
        root = root.child(mid);

        if !self.zen_mode && self.show_status_bar {
            root = root.child(render_status_bar(self, cx));
        }
        if let Some(ctx_menu) = render_global_context_menu(self, cx) {
            root = root.child(ctx_menu);
        }
        if let Some(modal) = &self.active_modal {
            root = root.child(render_active_modal(self, modal, window, cx));
        }
        // 根元素观测：所有 child 挂完之后统一注册（生产构建里是空操作）。
        use gpui_kit::TestSupportExt as _;
        root.test_support()
    }
}
