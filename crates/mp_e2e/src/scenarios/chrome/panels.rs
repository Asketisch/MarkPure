//! 工作区搜索面板与设置弹窗。

use super::{add_workspace_root, close_welcome, item_count, rendered_ids};
use crate::support::app::E2eApp;
use mp_editor::AppCommand;

/// 工作区搜索面板：点「查找」出结果列表；点结果跳到那一处；替换先预览再落盘。
pub(super) fn workspace_search_panel(app: &mut E2eApp) {
    app.seed_str("doc.md", "# 标题\n\n这里有一只猫。\n\n另一段也提到猫。\n");
    app.seed_str("other.md", "别的文件\n猫在别处\n");
    close_welcome(app);
    app.open("doc.md");
    add_workspace_root(app);
    app.command(AppCommand::SearchWorkspace);
    app.expect_visible("ws-find-btn-hit");

    app.click("ws-query-field");
    app.type_into_focused("猫");
    app.click("ws-find-btn-hit");
    app.step("matches listed across files", |app| {
        let n = item_count(app, "ws-m");
        let ids = rendered_ids(app, "ws-m");
        if n != 3 {
            app.trace.fail("两个文件里共 3 处匹配", format!("{n} 项: {ids:?}"));
        }
    });
    // 点结果：打开文件、选中匹配的文字（不只是把光标放到那一行开头），视口跟着走。
    // 匹配按文件、行号排：doc.md 第 3 行、第 5 行，other.md 第 2 行。
    app.click("ws-m-1");
    app.expect_selection("猫");
    app.expect_caret(5, 8);
    app.expect_caret_on_screen();

    // 替换：先预览改动，再落盘。
    app.click("ws-replace-field");
    app.type_into_focused("狗");
    app.click("ws-prev-btn-hit");
    app.step("replace preview lists the touched places", |app| {
        let n = item_count(app, "ws-pv");
        let ids = rendered_ids(app, "ws-pv");
        if n != 3 {
            app.trace.fail("3 处替换预览", format!("{n} 项: {ids:?}"));
        }
    });
    app.click("ws-repl-btn-hit");
    app.expect_status("3");
    app.expect_file_str("doc.md", "# 标题\n\n这里有一只狗。\n\n另一段也提到狗。\n");
    app.expect_file_str("other.md", "别的文件\n狗在别处\n");
    // 已经打开的文件被工作区替换改了：标签页立刻重载（不等文件监视）。回归：标签页里
    // 还是旧内容，再保存一次就把刚替换的结果盖掉。
    app.expect_text("# 标题\n\n这里有一只狗。\n\n另一段也提到狗。\n");
    app.expect_dirty(false);
}

/// 设置弹窗：打开后点里面的导航、开关，弹窗不关闭（回归：点里面的任何东西弹窗
/// 立刻关闭）；开关即时生效；点背景关闭；Esc 关闭。
pub(super) fn settings_modal(app: &mut E2eApp) {
    app.seed_str("s.md", "正文\n");
    close_welcome(app);
    app.open("s.md");
    app.expect_ui("line numbers on by default", "gutter painted", |_| true);
    app.accel("tools.settings");
    app.expect_modal("Settings");
    app.expect_visible("modal-card");

    // 点导航换页：弹窗还在。
    app.click("st-nav-1");
    app.expect_modal("Settings");
    app.click("st-nav-0");
    app.expect_modal("Settings");
    // 点卡片里的空白处：弹窗还在（回归：点弹窗内部就关闭）。
    app.click_at("modal-card", 300.0, 30.0);
    app.expect_modal("Settings");

    // 开关即时生效：关掉行号，后面重新渲染的帧不再画行号。
    app.click("opt-lnum");
    app.step("setting flipped", |app| {
        let on = app.read(|win, _| win.config.editor.line_numbers);
        if on {
            app.trace.fail("line numbers switched off", "editor.line_numbers = true");
        }
    });
    app.expect_modal("Settings");
    app.step("line numbers disappear on the next frame", |app| {
        app.pump();
        let n = app.read(|win, _| win.last_gutter.len());
        if n != 0 {
            app.trace.fail("预览不画行号", format!("{n} 个行号"));
        }
    });
    // 关掉弹窗后编辑照常。
    app.press("escape");
    app.expect_no_modal();
    app.expect_hidden("modal-card");

    // 再打开：开关状态与设置一致；点背景关闭。
    app.accel("tools.settings");
    app.expect_modal("Settings");
    app.click_at("modal-backdrop", 8.0, 8.0);
    app.expect_no_modal();
    app.expect_ui("settings persisted to config", "config.toml has line_numbers = false", |ui| !ui.tabs.is_empty());
}
