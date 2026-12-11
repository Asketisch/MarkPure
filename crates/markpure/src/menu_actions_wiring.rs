//! WYSIWYG 剪贴板/全选处理器。动作注册已收敛到 [`crate::command_registry::register_join_actions`]。

use crate::state::{MarkPureWindow, now_ms};
use gpui_kit::{ClipboardItem, Context};
use mt_core::selection::{Selection, SelectionRange};

pub fn wysiwyg_copy(win: &mut MarkPureWindow, cx: &mut Context<MarkPureWindow>) {
    if let Some(t) = win.manager.active_tab()
        && let Some(r) = t.selection.primary()
        && !r.is_empty()
    {
        let len = t.document.len_chars();
        let s = t.document.rope().slice(r.from().min(len)..r.to().min(len)).to_string();
        if !s.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(s));
        }
    }
}

pub fn wysiwyg_cut(win: &mut MarkPureWindow, cx: &mut Context<MarkPureWindow>) {
    if let Some(t) = win.manager.active_tab_mut()
        && let Some(r) = t.selection.primary().cloned()
        && !r.is_empty()
    {
        let len = t.document.len_chars();
        let (a, b) = (r.from().min(len), r.to().min(len));
        let s = t.document.rope().slice(a..b).to_string();
        if !s.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(s));
            t.document.replace(a, b, "");
            t.selection = Selection::single(a);
            t.commit_snapshot(now_ms());
            cx.notify();
        }
    }
}

pub fn wysiwyg_paste(win: &mut MarkPureWindow, cx: &mut Context<MarkPureWindow>) {
    if let Some(item) = cx.read_from_clipboard()
        && let Some(s) = item.text()
        && let Some(t) = win.manager.active_tab_mut()
    {
        mp_editor::insert_inline_text(t, &s, now_ms());
        cx.notify();
    }
}

pub fn wysiwyg_select_all(win: &mut MarkPureWindow, cx: &mut Context<MarkPureWindow>) {
    if let Some(t) = win.manager.active_tab_mut() {
        let len = t.document.len_chars();
        t.selection = Selection {
            ranges: vec![SelectionRange::new(0, len)],
            primary_index: 0,
        };
        cx.notify();
    }
}
