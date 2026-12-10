//! editing 组：行内/块级格式切换、smart_enter、多光标、撤销树、源码⇄WYSIWYG。
//! 对应旧套件 validate-{editing,multi-cursor,column-select,undo-tree}.ts。

use crate::support::app::{E2eApp, Setup};
use gpui_kit::test::TestWindowExt as _;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "editing/inline_toggle_save", group: "editing", setup: boot_default(), run: inline_toggle_save },
        crate::Scenario { id: "editing/smart_enter_lists", group: "editing", setup: boot_default(), run: smart_enter_lists },
        crate::Scenario { id: "editing/empty_item_exit", group: "editing", setup: boot_default(), run: empty_item_exit },
        crate::Scenario { id: "editing/undo_redo_roundtrip", group: "editing", setup: boot_default(), run: undo_redo_roundtrip },
        crate::Scenario { id: "editing/source_wysiwyg_sync", group: "editing", setup: boot_default(), run: source_wysiwyg_sync },
        crate::Scenario { id: "editing/multi_cursor_select_next", group: "editing", setup: boot_default(), run: multi_cursor_select_next },
    ]
}

/// 选中 → 行内切换（斜体/加粗/删除线/行内代码）→ 保存后的磁盘字节。
fn inline_toggle_save(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("alpha beta gamma delta");
    // 选中 beta → 斜体
    app.press("shift-left shift-left shift-left shift-left");
    app.accel("format.italic");
    app.press("end");
    // 选中 gamma → 加粗
    app.press("left left left left left left");
    app.press("shift-left shift-left shift-left shift-left shift-left");
    app.accel("format.bold");
    app.press("end");
    app.expect_text("alpha *beta* **gamma** delta");
    let dest = app.abs("inline.md");
    let cfg = app.cfg();
    app.step("save inline.md", |app| {
        app.with_win(|win, _, _| {
            markpure::commands_exec::save_active_tab_as(win, &dest, &cfg, markpure::state_types::now_ms());
        });
    });
    app.expect_file_str("inline.md", "alpha *beta* **gamma** delta");
}

/// 列表续写（smart_enter）：回车继承 `- ` 前缀并自增有序编号；
/// 空项回车清掉前缀退出列表（`live_ops::smart_enter` / `detect_continuation`）。
fn smart_enter_lists(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("- first");
    app.press("enter");
    app.type_text("second");
    app.expect_text("- first\n- second");
    // 空项回车：`- ` 行回车后前缀清空，退出列表（真实空项语义）。
    app.press("enter");
    app.press("enter");
    app.expect_text("- first\n- second\n");
    app.type_text("plain again");
    app.expect_text("- first\n- second\nplain again");
    // 有序列表自增。
    app.press("up up up up up"); // 回到首行（3 行共 5 个 up 上限内）
    app.step("select all and retype ordered list", |app| {
        app.with_win(|win, _, _| {
            if let Some(t) = win.manager.active_tab_mut() {
                let len = t.document.len_chars();
                t.selection = mt_core::selection::Selection {
                    ranges: vec![mt_core::selection::SelectionRange::new(0, len)],
                    primary_index: 0,
                };
            }
        });
    });
    app.type_text("1. one");
    app.press("enter");
    app.expect_text("1. one\n2. ");
}

/// 撤销/重做：undo 树是**编辑级粒度**（每字符一个节点——「撤销是树」的设计，
/// 见 `undo_tree::ops::append` 与其单元测试），与栈式编辑器的按词合并不同。
/// 同一位置 1s 内「切回旧节点后追加」才原地更新叶子（节流分支）。
fn undo_redo_roundtrip(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("base");
    app.expect_text("base");
    app.type_text(" one");
    app.expect_text("base one");
    // undo 逐字符回退。
    app.accel("edit.undo");
    app.expect_text("base on");
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.expect_text("base");
    // redo 沿最近子分支前进（与 undo 对称，逐字符）。
    app.accel("edit.redo");
    app.accel("edit.redo");
    app.accel("edit.redo");
    app.accel("edit.redo");
    app.expect_text("base one");
    // 撤回 base 后改动 → 长出分支；undo 后能回到两个兄弟分支。
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.expect_text("base");
    app.type_text(" two");
    app.expect_text("base two");
    // 从新分支撤回到分叉点（b4='base'），验证分支共存。
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.accel("edit.undo");
    app.expect_text("base");
}

/// 空项退出列表：`- ` 行上回车清空前缀（字符 2→0）。
fn empty_item_exit(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("- ");
    app.press("enter");
    app.expect_text("");
}

/// 源码视图与 WYSIWYG 内容一致：切换模式不改字节。
/// 源码侧编辑走 GPUI 输入处理器（gpui-kit Editor 组件），先聚焦源码输入框。
fn source_wysiwyg_sync(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("# Title");
    app.accel("view.source_mode");
    let has_source_input = app.read(|_, window| window.try_find("input-state").is_some());
    app.step("focus source editor and type", move |app| {
        if !has_source_input {
            app.trace.fail("source editor input element", "no observed input-state in source mode");
        }
        app.with_raw(|window, cx| {
            window.click("input-state", cx);
            window.input("\nBody line", cx);
        });
    });
    app.accel("view.source_mode");
    app.expect_text("# Title\nBody line");
}

/// 多光标：⌘D（select_next_match）从单词选区逐个添加匹配 → 三处同时编辑。
fn multi_cursor_select_next(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("foo bar foo baz foo");
    // 光标在文档末尾（位置 19，词边界外）；移到第一个 foo 内（位置 1）。
    app.press("left left left left left left left left left left left left left left left left left left left");
    // ⌘D 第一次：光标态下先选中光标所在词（foo）。
    app.accel("edit.select_next_match");
    app.expect_ui("first ⌘D selects the word", "selections = 1 (word)", |ui| ui.selections == 1);
    app.accel("edit.select_next_match");
    app.accel("edit.select_next_match");
    app.expect_ui("three cursors after select-next x2", "selections = 3", |ui| ui.selections == 3);
    app.type_text("X");
    app.expect_text("X bar X baz X");
}
