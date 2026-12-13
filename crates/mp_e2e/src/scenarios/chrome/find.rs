//! 查找栏与命令面板：打开即聚焦、边打边筛、键盘与鼠标两条操作路径、Esc 关闭后焦点回到
//! 编辑区。

use super::{close_welcome, item_count};
use crate::support::app::E2eApp;
use mp_editor::AppCommand;

/// 查找栏：⌘F 打开即聚焦查询框（编辑区里有选区就带进去）；边打边筛、当前匹配
/// 立刻被选中（不分大小写）；回车 / Shift+回车与按钮在匹配之间循环跳转，焦点留在
/// 查询框里；全部替换按匹配区间、不分大小写；Esc 关闭并把焦点交还编辑区。
pub(super) fn find_bar(app: &mut E2eApp) {
    let text = "alpha beta alpha\nsecond Beta line\n";
    close_welcome(app);
    app.seed_str("find.md", text);
    app.open("find.md");
    app.expect_hidden("find-bar");
    // 刚打开文件、还没点过编辑区：⌘F 照样生效。
    app.accel("edit.find");
    app.expect_visible("find-bar");
    app.expect_ui("find bar open", "find_open = true", |ui| ui.find_open);

    app.type_into_focused("beta");
    app.expect_ui("2 matches, case-insensitive", "find_matches = 2", |ui| ui.find_matches == 2);
    app.expect_ui("first match current", "find_index = 1", |ui| ui.find_index == 1);
    // 边打边筛：当前匹配已经被选中，文档没被改动。
    app.expect_selection("beta");
    app.expect_text(text);
    // 回车跳到下一个匹配（循环），焦点留在查询框里；Shift+回车往回。
    app.press("enter");
    app.expect_selection("Beta");
    app.expect_ui("second match current", "find_index = 2", |ui| ui.find_index == 2);
    app.press("enter");
    app.expect_selection("beta");
    app.press("shift-enter");
    app.expect_selection("Beta");
    app.expect_text(text);
    // 点「下一个」「上一个」同样跳。
    // 回归：选中匹配时浮动格式条盖在查找栏的按钮上，点「下一个」点到的是「斜体」。
    app.expect_hidden("sel-toolbar");
    app.click("find-next-hit");
    app.expect_selection("beta");
    app.click("find-prev-hit");
    app.expect_selection("Beta");

    // 没有匹配：计数归零，回车不挪光标。
    app.click("find-field");
    // 回归：输入框里的 ⌘A 全选输入框自己的文字，不是整篇文档。
    app.press("cmd-a");
    app.type_into_focused("zzz");
    app.expect_ui("no match", "find_matches = 0", |ui| ui.find_matches == 0);
    app.press("enter");
    app.expect_ui("still no match, no jump", "find_matches = 0", |ui| ui.find_matches == 0);
    app.expect_selection("Beta");

    // 替换：全部替换按匹配区间、不分大小写。
    app.click("find-field");
    app.press("cmd-a");
    app.type_into_focused("beta");
    app.expect_selection("beta");
    app.click("replace-field");
    app.type_into_focused("gamma");
    app.click("find-repl-hit");
    app.expect_text("alpha gamma alpha\nsecond gamma line\n");
    app.expect_ui("replaced: nothing left to find", "find_matches = 0", |ui| ui.find_matches == 0);

    // Esc 关闭查找栏，焦点回到编辑区：接着打字落在光标处。
    app.press("escape");
    app.expect_hidden("find-bar");
    app.expect_ui("find bar closed", "find_open = false", |ui| !ui.find_open);
    // 替换后选区收成光标，停在替换过的那一处：接着打字插在它前面，不吃掉半个词。
    app.expect_caret(1, 7);
    app.type_text("X");
    app.expect_text("alpha Xgamma alpha\nsecond gamma line\n");

    // 编辑区里有选区时 ⌘F：选中的文字成为查询（并全选，接着打字就是新查询）。
    // 字节：第 1 行 19 字节；second 19–25、空格 25、gamma 26–31、line 32–36。
    app.drag_bytes(32, 0.1, 35, 0.9);
    app.expect_selection("line");
    app.accel("edit.find");
    app.expect_ui("selection prefills the query", "find_matches = 1", |ui| ui.find_matches == 1);
    app.expect_selection("line");
    app.type_into_focused("s");
    app.expect_ui("typing replaces the prefilled query", "find_matches = 1", |ui| ui.find_matches == 1);
    app.expect_selection("s");
}

/// 命令面板：打开即聚焦输入框；边打边筛；回车执行选中项；也能用鼠标点选；Esc 取消。
pub(super) fn command_palette(app: &mut E2eApp) {
    close_welcome(app);
    app.seed_str("a.md", "# A\n");
    app.open("a.md");
    app.expect_ui("sidebar on", "sidebar = true", |ui| ui.sidebar);

    app.accel("tools.command_palette");
    app.expect_modal("CommandPalette");
    app.expect_visible("cp-list");
    app.type_into_focused("sidebar");
    app.step("list narrows to matching commands", |app| {
        let n = item_count(app, "cp");
        if n == 0 || n > 4 {
            app.trace.fail("筛出几个与侧栏有关的命令", format!("{n} 项"));
        }
    });
    app.press("enter");
    app.expect_no_modal();
    app.expect_ui("the selected command ran", "sidebar = false", |ui| !ui.sidebar);

    // 执行完焦点回到编辑区：直接打字落在光标处。
    app.press("cmd-up");
    app.type_text("!");
    app.expect_text("!# A\n");

    // 鼠标点选：点列表项执行对应的命令。
    app.accel("tools.command_palette");
    app.type_into_focused("zen");
    app.click("cp-0");
    app.expect_no_modal();
    app.expect_ui("zen mode on", "zen = true", |ui| ui.zen);
    app.command(AppCommand::ViewToggleZenMode);
    app.expect_ui("zen mode off", "zen = false", |ui| !ui.zen);

    // ↓ 在结果里移动选中项，Esc 取消、不执行任何命令。
    let theme_before = app.read(|win, _| format!("{:?}", win.config.theme));
    app.accel("tools.command_palette");
    app.type_into_focused("theme");
    app.press("down down");
    app.press("escape");
    app.expect_no_modal();
    app.step("cancelled: nothing ran", |app| {
        let theme = app.read(|win, _| format!("{:?}", win.config.theme));
        if theme != theme_before {
            app.trace.fail(format!("主题仍是 {theme_before}"), format!("主题变成了 {theme}"));
        }
    });

    // 没有匹配的命令：提示一行，回车不做事。
    app.accel("tools.command_palette");
    app.type_into_focused("zzzzqq");
    app.step("no results", |app| {
        let n = item_count(app, "cp");
        if n != 0 {
            app.trace.fail("没有匹配的命令", format!("{n} 项"));
        }
    });
    app.press("enter");
    app.expect_modal("CommandPalette");
    app.press("escape");
    app.expect_no_modal();
}
