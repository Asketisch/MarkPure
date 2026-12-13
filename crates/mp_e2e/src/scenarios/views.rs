//! views 组：视图模式（状态栏芯片循环、预览只读、分屏同步）、专注 / Zen / 打字机、
//! 滚动与视口跟随光标、大纲跳转与长大纲的窗口化。

use crate::support::app::{E2eApp, Setup};
use crate::support::ui::id_name;
use gpui_kit::{ScrollDelta, point, px, test::{TestQueryExt as _, TestWindowExt as _}};
use mp_editor::AppCommand;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "views/mode_chip_cycle", group: "views", setup: boot_default(), run: mode_chip_cycle },
        crate::Scenario { id: "views/preview_is_read_only", group: "views", setup: boot_default(), run: preview_is_read_only },
        crate::Scenario { id: "views/split_pane_sync", group: "views", setup: boot_default(), run: split_pane_sync },
        crate::Scenario { id: "views/zen_focus_typewriter", group: "views", setup: boot_default(), run: zen_focus_typewriter },
        crate::Scenario { id: "views/scroll_follows_caret", group: "views", setup: boot_default(), run: scroll_follows_caret },
        crate::Scenario { id: "views/outline_click_scrolls", group: "views", setup: boot_default(), run: outline_click_scrolls },
    ]
}

/// 上一帧画出的行号（源码行号，自上而下）。行号是画布绘制产物，先渲染一帧再读。
fn gutter_lines(app: &mut E2eApp) -> Vec<usize> {
    app.pump();
    app.read(|win, _| win.last_gutter.iter().map(|g| g.line).collect())
}

/// 某个块里锚点覆盖的视觉行数（顶边相差 ≥ 4px 算不同行）。
fn visual_rows(app: &mut E2eApp, block: usize) -> usize {
    app.pump();
    app.read(|win, _| {
        let mut tops: Vec<f32> = Vec::new();
        for a in &win.laid_doc.blocks[block].anchors {
            if !tops.iter().any(|t| (t - a.y).abs() < 4.0) {
                tops.push(a.y);
            }
        }
        tops.len()
    })
}

/// 上一帧登记的、id 以 `prefix` 开头的元素 id（含滚出视口的）。
fn rendered_ids(app: &mut E2eApp, prefix: &str) -> Vec<String> {
    app.pump();
    app.with_raw(|window, _| {
        window
            .elements()
            .iter()
            .filter_map(|el| el.path().last().map(id_name))
            .filter(|id| id.starts_with(prefix))
            .collect()
    })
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

fn expect_visual_rows(app: &mut E2eApp, block: usize, expected: usize, what: &str) {
    let rows = visual_rows(app, block);
    if rows != expected {
        app.trace.fail(what.to_string(), format!("第 {block} 块有 {rows} 个视觉行"));
    }
}

/// 源码编辑器（左侧 / 源码模式）里的文字。
fn source_text(app: &mut E2eApp) -> String {
    app.pump();
    let source = app.read(|win, _| win.source_editor.clone());
    app.with_raw(|_, cx| source.read(cx).value().to_string())
}

/// 源码编辑器里的光标 `(行, 字符)`，0 起。
fn source_caret(app: &mut E2eApp) -> (u32, u32) {
    app.pump();
    let source = app.read(|win, _| win.source_editor.clone());
    app.with_raw(|_, cx| {
        let pos = source.read(cx).cursor_position();
        (pos.line, pos.character)
    })
}

/// 状态栏的模式芯片每点一次换到下一种视图；⌘/ 在所见即所得与源码之间切换。
fn mode_chip_cycle(app: &mut E2eApp) {
    app.seed_str("modes.md", "# 标题\n\n正文\n");
    app.open("modes.md");
    app.expect_ui("opens in WYSIWYG", "view_mode = Wysiwyg", |ui| ui.view_mode == "Wysiwyg");
    app.expect_visible("wysiwyg-stage");

    app.click("st-mode-chip");
    app.expect_ui("chip switches to Source", "view_mode = Source", |ui| ui.view_mode == "Source");
    app.expect_visible("source-editor");
    app.click("st-mode-chip");
    app.expect_ui("chip switches to Split", "view_mode = Split", |ui| ui.view_mode == "Split");
    app.expect_visible("source-editor");
    app.expect_visible("wysiwyg-stage");
    app.click("st-mode-chip");
    app.expect_ui("chip returns to WYSIWYG", "view_mode = Wysiwyg", |ui| ui.view_mode == "Wysiwyg");

    // 切换视图不改字节。
    app.expect_text("# 标题\n\n正文\n");
    app.accel("view.source_mode");
    app.expect_ui("⌘/ switches to Source", "view_mode = Source", |ui| ui.view_mode == "Source");
    app.accel("view.source_mode");
    app.expect_ui("⌘/ switches back", "view_mode = Wysiwyg", |ui| ui.view_mode == "Wysiwyg");
}

/// 预览是阅读视图：不画行号、软换行按 CommonMark 折行、不接受编辑。
fn preview_is_read_only(app: &mut E2eApp) {
    let text = "# 标题\n\n第一行\n第二行\n\n- [ ] 待办\n";
    app.seed_str("read.md", text);
    app.open("read.md");
    app.focus_editor();
    expect_gutter(app, "edit view paints line numbers", &[1, 3, 4, 6]);
    expect_visual_rows(app, 1, 2, "编辑视图里软换行各占一行");

    app.command(AppCommand::ViewTogglePreviewMode);
    app.expect_ui("preview mode", "view_mode = Preview", |ui| ui.view_mode == "Preview");
    expect_gutter(app, "预览不画行号", &[]);
    expect_visual_rows(app, 1, 1, "预览把软换行折成一行");

    // 预览里敲字、退格都不改文档。
    app.focus_editor();
    app.type_text("xyz");
    app.press("backspace backspace enter");
    app.expect_text(text);
    app.expect_dirty(false);

    // 状态栏芯片是出口：回到所见即所得，行号与逐行显示恢复。
    app.click("st-mode-chip");
    app.expect_ui("chip leaves preview", "view_mode = Wysiwyg", |ui| ui.view_mode == "Wysiwyg");
    expect_gutter(app, "行号恢复", &[1, 3, 4, 6]);
    expect_visual_rows(app, 1, 2, "软换行恢复逐行显示");
}

/// 分屏：左源码、右所见即所得是同一份文档，任一侧的编辑都立刻反映到另一侧。
fn split_pane_sync(app: &mut E2eApp) {
    app.seed_str("split.md", "标题\n\n正文\n");
    app.open("split.md");
    app.command(AppCommand::ViewToggleSplitMode);
    app.expect_ui("split view", "view_mode = Split", |ui| ui.view_mode == "Split");
    app.expect_visible("source-editor");
    app.expect_visible("wysiwyg-stage");

    // 右侧（所见即所得）输入：左侧源码立刻跟上。点画布会把光标放到中间，
    // ⌘↑ 先回文首。
    app.focus_editor();
    app.press("cmd-up");
    app.expect_caret(1, 1);
    app.type_text("新");
    app.expect_text("新标题\n\n正文\n");
    app.step("source pane follows wysiwyg edits", |app| {
        let src = source_text(app);
        if src != "新标题\n\n正文\n" {
            app.trace.fail("源码区 = 新标题\\n\\n正文\\n", format!("源码区 = {src:?}"));
        }
    });

    // 源码区里的光标跟着文档光标走（停在「新」后面），在这里接着输入：
    // 右侧立刻跟上。
    app.step("source caret mirrors the document caret", |app| {
        let pos = source_caret(app);
        if pos != (0, 1) {
            app.trace.fail("源码区光标在第 1 行第 2 个字符处", format!("源码区光标在 {}:{}", pos.0, pos.1));
        }
    });
    app.type_in_source("尾");
    app.expect_text("新尾标题\n\n正文\n");
    // 回到所见即所得，内容不变。
    app.command(AppCommand::ViewToggleSplitMode);
    app.expect_ui("back to wysiwyg", "view_mode = Wysiwyg", |ui| ui.view_mode == "Wysiwyg");
    app.expect_text("新尾标题\n\n正文\n");
}

/// Zen 模式收起全部界面；专注模式只淡化非当前块；打字机滚动把光标行钉在固定高度，
/// 但滚轮仍能滚走阅读（不动光标就不被拽回）。
fn zen_focus_typewriter(app: &mut E2eApp) {
    let md: String = (0..120).map(|i| format!("第 {i} 行内容\n\n")).collect();
    app.seed_str("long.md", &md);
    app.open("long.md");
    app.expect_ui("sidebar and inspector on", "sidebar = true", |ui| ui.sidebar && ui.inspector.is_some());

    app.command(AppCommand::ViewToggleZenMode);
    app.expect_ui("zen mode hides chrome", "zen = true, sidebar = false", |ui| ui.zen && !ui.sidebar && ui.inspector.is_none());
    // Zen 里照样能写（点画布会把光标放到中间，先 ⌘↑ 回文首）。
    app.focus_editor();
    app.press("cmd-up");
    app.expect_caret(1, 1);
    app.type_text("禅");
    app.expect_text_contains("禅第 0 行内容");
    app.command(AppCommand::ViewToggleZenMode);
    app.expect_ui("zen off restores the sidebar", "zen = false, sidebar = true", |ui| !ui.zen && ui.sidebar);

    app.command(AppCommand::ViewToggleFocusMode);
    app.expect_ui("focus mode on", "focus = true", |ui| ui.focus);
    app.command(AppCommand::ViewToggleFocusMode);
    app.expect_ui("focus mode off", "focus = false", |ui| !ui.focus);

    // 打字机：光标走到文档中段后，光标行停在视口上方约 260px 处。
    app.command(AppCommand::ViewToggleTypewriter);
    app.expect_ui("typewriter on", "typewriter = true", |ui| ui.typewriter);
    app.press("cmd-down");
    for _ in 0..30 {
        app.press("up");
    }
    let pinned = app.caret_from_view_top();
    if pinned.is_none_or(|d| (d - 260.0).abs() > 4.0) {
        app.trace.fail("光标行距视口顶部 260px（打字机）", format!("距顶部 {pinned:?}"));
    }
    // 滚轮上滚 400px 阅读：不动光标，页面停在读的位置。
    let before = app.scroll_y();
    app.scroll_canvas(-400.0);
    let scrolled = app.scroll_y();
    if (before - scrolled - 400.0).abs() > 1.0 {
        app.trace.fail("滚轮上滚 400px", format!("滚动位置 {before:.0} → {scrolled:.0}"));
    }
    app.pump();
    app.pump();
    let stayed = app.scroll_y();
    if (stayed - scrolled).abs() > 0.5 {
        app.trace.fail("不动光标时视口不被打字机拽回", format!("滚动位置 {scrolled:.0} → {stayed:.0}"));
    }
    // 光标一动，重新对齐到打字机行。
    app.press("down");
    let again = app.caret_from_view_top();
    if again.is_none_or(|d| (d - 260.0).abs() > 4.0) {
        app.trace.fail("光标移动后回到打字机行（距顶部 260px）", format!("距顶部 {again:?}"));
    }
    app.command(AppCommand::ViewToggleTypewriter);
    app.expect_ui("typewriter off", "typewriter = false", |ui| !ui.typewriter);
}

/// 视口跟着光标走：方向键把光标带出视口时页面滚动，光标始终在屏幕里；滚轮滚走
/// 阅读时不动光标就不会被拽回。
fn scroll_follows_caret(app: &mut E2eApp) {
    let md: String = (0..120).map(|i| format!("第 {i} 行内容\n\n")).collect();
    app.seed_str("long.md", &md);
    app.open("long.md");
    app.focus_editor();
    // 点画布会把光标放到中间：⌘↑ 回文首，从第一行开始走。
    app.press("cmd-up");
    app.expect_caret(1, 1);
    app.expect_scroll_between(0.0, 0.0);

    for _ in 0..70 {
        app.press("down");
    }
    app.expect_scroll_between(1.0, f32::MAX);
    app.expect_caret_on_screen();
    for _ in 0..70 {
        app.press("up");
    }
    app.expect_caret(1, 1);
    app.expect_scroll_between(0.0, 0.0);

    // 滚轮滚到中段阅读：之后什么都不做，页面就停在那里。
    app.scroll_canvas(900.0);
    let scrolled = app.scroll_y();
    if scrolled < 600.0 {
        app.trace.fail("滚轮向下滚了约 900px", format!("scroll_y = {scrolled:.0}"));
    }
    app.pump();
    app.pump();
    let stayed = app.scroll_y();
    if (stayed - scrolled).abs() > 0.5 {
        app.trace.fail("不动光标时视口不被拽回", format!("滚动位置 {scrolled:.0} → {stayed:.0}"));
    }

    // 在屏幕外敲字：光标动了，视口回到光标处，新输入看得见。
    app.type_text("顶");
    app.expect_caret_on_screen();
    app.expect_scroll_between(0.0, 0.0);
    app.expect_text_contains("顶第 0 行内容");

    // ⌘↓ 到文尾再回车输入：新的一行始终在屏幕里。
    app.press("cmd-down");
    app.press("enter");
    app.type_text("尾行");
    app.expect_caret_on_screen();
    app.expect_text_contains("尾行");

    // 滚动范围有上下限：到了底部再滚不会越出文档。
    for _ in 0..8 {
        app.scroll_canvas(4_000.0);
    }
    let (y, height, view) = app.read(|win, _| {
        (
            win.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0),
            win.laid_doc.total_height,
            win.last_canvas_bounds.map(|b| markpure::wysiwyg_canvas::pf(b.size.height)).unwrap_or(0.0),
        )
    });
    if y > height - view + 1.0 {
        app.trace.fail("滚动位置不超过「文档高度 − 视口高度」", format!("scroll_y = {y:.0}, 上限 = {:.0}", height - view));
    }
}

/// 大纲：点一个标题跳到那一节；几百个标题的长大纲只排版滚动位置附近的行。
fn outline_click_scrolls(app: &mut E2eApp) {
    let md: String = (0..300).map(|i| format!("## 第 {i} 节\n\n第 {i} 节的正文。\n\n")).collect();
    app.seed_str("book.md", &md);
    app.open("book.md");

    // `elements()` 只报出落在滚动视口里的行：以此验证滚动位置 → 可见行的对应。
    let visible_rows = |app: &mut E2eApp| -> Vec<usize> {
        rendered_ids(app, "outline-item-")
            .iter()
            .filter_map(|id| id.trim_start_matches("outline-item-").parse().ok())
            .collect()
    };
    app.step("outline starts at the first heading", |app| {
        let rows = visible_rows(app);
        if !(rows.contains(&0) && !rows.contains(&299)) || rows.len() < 10 {
            app.trace.fail("开头几行可见（含 0，不含 299）", format!("可见行 {rows:?}"));
        }
    });

    // 点第 3 节：编辑区滚到那一节，光标落在标题行首。
    app.click("outline-item-3");
    app.expect_caret(13, 1);
    app.expect_scroll_between(1.0, f32::MAX);
    app.expect_caret_on_screen();

    // 滚动大纲：窗口跟着滚动位置走，中段的行出现、开头的不见了。
    app.step("scroll the outline down", |app| {
        app.with_raw(|window, cx| window.scroll("insp-body", ScrollDelta::Pixels(point(px(0.0), px(-4_500.0))), cx));
    });
    app.step("outline follows its scroll", |app| {
        let rows = visible_rows(app);
        let has = |n: usize| rows.contains(&n);
        if !(has(150) && !has(0) && !has(299)) {
            app.trace.fail("滚过 150 行后可见的是中段（含 150，不含 0、299）", format!("可见行 {rows:?}"));
        }
    });

    // 滚到底：最后一行出现；点它同样能跳到那一节。
    app.step("scroll the outline to the bottom", |app| {
        app.with_raw(|window, cx| window.scroll("insp-body", ScrollDelta::Pixels(point(px(0.0), px(-1_000_000.0))), cx));
    });
    app.step("outline reaches the last row", |app| {
        let rows = visible_rows(app);
        if !rows.contains(&299) {
            app.trace.fail("滚到底后可见最后一行（299）", format!("可见行 {rows:?}"));
        }
    });
    app.click("outline-item-299");
    app.expect_caret(1_197, 1);
    app.expect_caret_on_screen();
}
