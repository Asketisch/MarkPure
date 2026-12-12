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
        crate::Scenario { id: "editing/line_numbers_follow_enter", group: "editing", setup: boot_default(), run: line_numbers_follow_enter },
    ]
}

/// 上一帧画出的行号（源码行号，自上而下）。行号是画布绘制产物，先渲染一帧再读。
fn gutter_lines(app: &mut E2eApp) -> Vec<usize> {
    app.pump();
    app.read(|win, _| win.last_gutter.iter().map(|g| g.line).collect())
}

fn expect_gutter(app: &mut E2eApp, what: &str, expected: &[usize]) {
    let want = expected.to_vec();
    app.step(format!("expect {what}"), move |app| {
        let got = gutter_lines(app);
        if got != want {
            app.trace.fail(format!("行号 {want:?}"), format!("实际 {got:?}"));
        }
    });
}

fn set_view_mode(app: &mut E2eApp, mode: mp_editor::ViewMode) {
    app.step(format!("switch to {mode:?}"), |app| {
        app.update_entity(|win, _, cx| {
            if let Some(tab) = win.manager.active_tab_mut() {
                tab.view_mode = mode;
            }
            cx.notify();
        });
    });
}

/// 一个块里锚点覆盖的视觉行数（顶边相差 ≥ 4px 算不同行）。
fn expect_visual_rows(app: &mut E2eApp, what: &str, expected: usize) {
    app.pump();
    let rows = app.read(|win, _| {
        let mut tops: Vec<f32> = Vec::new();
        for a in &win.laid_doc.blocks[0].anchors {
            if !tops.iter().any(|t| (t - a.y).abs() < 4.0) {
                tops.push(a.y);
            }
        }
        tops.len()
    });
    if rows != expected {
        app.trace.fail(what.to_string(), format!("首块视觉行数 {rows}"));
    }
}

/// 行号栏跟随回车。回归：默认配置是严格 CommonMark（`soft_breaks=false`），回车
/// 插入的是软换行；旧实现把它折成同一行里的记号——「打了换行看不见」，行号也
/// 无从逐行对应。现在编辑视图里每个源码行各占一行，行号是源码行号。
fn line_numbers_follow_enter(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("第一行");
    expect_gutter(app, "首行编号 1", &[1]);
    app.press("enter");
    app.type_text("第二行");
    app.press("enter");
    app.type_text("第三行");
    app.expect_text("第一行\n第二行\n第三行");
    expect_gutter(app, "每次回车开启新的一行并递增行号", &[1, 2, 3]);

    // 每个行号各占一个视觉行（自上而下、间距不小于一个正文行高），位于内容列
    // 左侧；光标停在第 3 行，只有它的行号高亮。
    app.step("numbers stack vertically left of the content column", |app| {
        let (nums, line_h, content_left_x, active) = app.read(|win, _| {
            let line_h = win.laid_doc.blocks[0].anchors.first().map(|a| a.h).unwrap_or(0.0);
            let canvas_x = win.last_canvas_bounds.map(|b| markpure::wysiwyg_canvas::pf(b.origin.x)).unwrap_or(0.0);
            let active = win.last_gutter.iter().filter(|g| g.active).map(|g| g.line).collect::<Vec<_>>();
            (win.last_gutter.clone(), line_h, canvas_x + win.laid_doc.content_left, active)
        });
        for w in nums.windows(2) {
            let gap = w[1].screen_rect.y - w[0].screen_rect.y;
            if gap < line_h - 0.5 {
                app.trace.fail("行号逐行下移".to_string(), format!("间距 {gap:.1} < 行高 {line_h:.1}: {nums:?}"));
            }
        }
        if nums.iter().any(|g| g.screen_rect.right() > content_left_x - 24.0) {
            app.trace.fail("行号在内容列左侧".to_string(), format!("content_left_x={content_left_x:.1}, gutter={nums:?}"));
        }
        if active != vec![3] {
            app.trace.fail("光标所在行（第 3 行）的行号高亮".to_string(), format!("active={active:?}"));
        }
    });

    // 空行在排版里没有自己的行：行号跳号，读者由此知道中间有空行。
    app.seed_str("skip.md", "# 标题\n\n正文一\n\n正文二\n");
    app.open("skip.md");
    expect_gutter(app, "空行处行号跳号", &[1, 3, 5]);

    // 预览是阅读视图：不画行号，软换行按 CommonMark 折回一行；切回所见即所得
    // 后恢复逐行编号（排版缓存不得把折叠后的图元串用过来）。
    app.seed_str("soft.md", "第一行\n第二行\n第三行\n");
    app.open("soft.md");
    expect_gutter(app, "编辑视图逐行编号", &[1, 2, 3]);
    expect_visual_rows(app, "编辑视图里软换行各占一行", 3);
    set_view_mode(app, mp_editor::ViewMode::Preview);
    expect_gutter(app, "预览不画行号", &[]);
    expect_visual_rows(app, "预览把软换行折成一行", 1);
    set_view_mode(app, mp_editor::ViewMode::Wysiwyg);
    expect_gutter(app, "回到所见即所得恢复逐行编号", &[1, 2, 3]);
    expect_visual_rows(app, "回到编辑视图软换行恢复逐行", 3);

    // 设置里的「行号」开关：此前配置项存在却没有任何入口，也不被任何视图消费。
    app.command(mp_editor::AppCommand::ToolsSettings);
    app.expect_visible("opt-lnum");
    app.click("opt-lnum");
    app.press("escape");
    app.expect_no_modal();
    expect_gutter(app, "设置里关闭行号后不再绘制", &[]);
    app.step("config.toml records line_numbers = false", |app| {
        let text = std::fs::read_to_string(app.config_dir.join("config.toml")).expect("config.toml exists");
        if !text.contains("line_numbers = false") {
            app.trace.fail("config.toml has line_numbers = false", text.lines().take(12).collect::<Vec<_>>().join("\n"));
        }
    });
}

/// 选中 → 行内切换（斜体、加粗）→ 续写 → 保存后的磁盘字节。
///
/// 行内格式走应用真实工作流：先选中文本再触发切换（`toggle_inline_wrap` 无选区时
/// 只插入标记字符）。斜体走 ⌘I；加粗按设计**不绑快捷键**（⌘B 归侧栏开关，见
/// `keymap.rs`），走工具栏的 B 按钮。
fn inline_toggle_save(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("alpha beta gamma delta");
    // 光标在行尾（位置 22）。左移 12 格到 beta 之后，再向左扩选 4 格 = `beta`。
    app.press("left left left left left left left left left left left left");
    app.press("shift-left shift-left shift-left shift-left");
    app.accel("format.italic");
    app.expect_text("alpha *beta* gamma delta");
    // 行尾（24）左移 6 格到 gamma 之后，向左扩选 5 格 = `gamma`。
    app.press("end");
    app.press("left left left left left left");
    app.press("shift-left shift-left shift-left shift-left shift-left");
    app.click("ft-b-hit");
    app.expect_text("alpha *beta* **gamma** delta");
    // 点工具栏不夺走正文焦点：不重新点击正文，直接在行尾续写。
    app.press("end");
    app.type_text(" text.");
    app.expect_text("alpha *beta* **gamma** delta text.");
    let dest = app.abs("inline.md");
    let cfg = app.cfg();
    app.step("save inline.md", |app| {
        app.with_win(|win, _, _| {
            markpure::commands_exec::save_active_tab_as(win, &dest, &cfg, markpure::state_types::now_ms());
        });
    });
    app.expect_file_str("inline.md", "alpha *beta* **gamma** delta text.");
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
    // `input-state` 与侧栏、检查器里的输入框同名：限定在源码编辑器作用域内定位，
    // 无作用域的查询遇到多个同名元素会直接 panic。
    let mut found = false;
    app.step("focus source editor and type", |app| {
        app.with_raw(|window, cx| {
            let mut scope = window.within("source-editor");
            found = scope.try_find("input-state").is_some();
            if found {
                scope.click("input-state", cx);
                scope.input("\nBody line", cx);
            }
        });
        if !found {
            app.trace.fail("source editor input element", "no observed input-state inside source-editor");
        }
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
