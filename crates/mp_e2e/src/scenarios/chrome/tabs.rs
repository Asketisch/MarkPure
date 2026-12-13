//! 标签页管理：快速切换器、标签页的新建 / 切换 / 关闭、关闭未保存标签页的确认对话框。

use super::{add_workspace_root, close_welcome, expect_modal_prefix, tab_id, tabs};
use crate::support::app::E2eApp;

/// 快速切换器：按文件名筛工作区文件，回车 / 点选打开；已经打开的文件切过去而不是
/// 再开一个标签页；Esc 取消。
pub(super) fn quick_switcher(app: &mut E2eApp) {
    app.seed_str("alpha.md", "# alpha\n");
    app.seed_str("beta.md", "# beta\n");
    app.seed_str("notes/gamma.md", "# gamma\n");
    close_welcome(app);
    app.open("alpha.md");
    add_workspace_root(app);

    app.accel("search.quick_switcher");
    app.expect_modal("QuickSwitcher");
    app.type_into_focused("gam");
    app.press("enter");
    app.expect_no_modal();
    app.expect_tabs(&["alpha.md", "gamma.md"]);
    app.expect_text("# gamma\n");

    // 点选。
    app.accel("search.quick_switcher");
    app.type_into_focused("beta");
    app.click("qs-0");
    app.expect_no_modal();
    app.expect_tabs(&["alpha.md", "gamma.md", "beta.md"]);
    app.expect_text("# beta\n");

    // 已经打开的文件：切过去，不重复开标签页。
    app.accel("search.quick_switcher");
    app.type_into_focused("alpha");
    app.press("enter");
    app.expect_no_modal();
    app.expect_tabs(&["alpha.md", "gamma.md", "beta.md"]);
    app.expect_text("# alpha\n");

    // Esc 取消：什么都没打开。
    app.accel("search.quick_switcher");
    app.press("escape");
    app.expect_no_modal();
    app.expect_tabs(&["alpha.md", "gamma.md", "beta.md"]);
}

/// 标签页：打开第一个文件就地占用启动时的空白「未命名」；「新建标签页」加一页；
/// 点标签页切换（各自的文档与光标互不干扰）；关闭干净的标签页直接关。
pub(super) fn tabs_open_switch_close(app: &mut E2eApp) {
    app.seed_str("one.md", "第一份\n");
    app.seed_str("two.md", "第二份\n");
    close_welcome(app);
    app.open("one.md");
    app.expect_tabs(&["one.md"]);

    app.click("tab-new-btn");
    app.expect_tabs(&["one.md", "Untitled"]);
    app.type_text("草稿");
    app.expect_text("草稿");
    let (_, untitled) = tabs(app);

    // 打开第二个文件：新开一页。
    app.open("two.md");
    app.expect_tabs(&["one.md", "Untitled*", "two.md"]);

    // 点标签页切换：各自的文档分开。
    let one = tab_id(app, 0);
    app.click("tab-".to_string() + &one);
    app.expect_text("第一份\n");
    app.click(format!("tab-{untitled}"));
    app.expect_text("草稿");
    app.expect_dirty(true);

    // 关闭干净的标签页：直接关，活动标签页落到相邻的一页。
    let two = tab_id(app, 2);
    app.click("tab-".to_string() + &two);
    app.expect_text("第二份\n");
    app.click(format!("tab-cls-{two}"));
    app.expect_no_modal();
    app.expect_tabs(&["one.md", "Untitled*"]);
    app.expect_text("草稿");
}

/// 关闭有未保存修改的标签页：弹确认对话框；「取消」留下，「不保存」丢弃（不落盘），
/// 「保存」走另存。回归：对话框里的按钮此前点不到（点击穿透到背景层）。
pub(super) fn unsaved_tab_dialog(app: &mut E2eApp) {
    app.seed_str("base.md", "底稿\n");
    close_welcome(app);
    app.open("base.md");
    app.click("tab-new-btn");
    app.type_text("没保存的草稿");
    let (_, untitled) = tabs(app);

    app.click(format!("tab-cls-{untitled}"));
    expect_modal_prefix(app, "UnsavedClose");
    app.expect_visible("uc-cancel-hit");
    // 「取消」：标签页还在，修改还在。
    app.click("uc-cancel-hit");
    app.expect_no_modal();
    app.expect_tabs(&["base.md", "Untitled*"]);
    app.expect_text("没保存的草稿");

    // 改过的已保存文件同样要确认；「不保存」丢弃修改，磁盘上的文件不变。
    let base = tab_id(app, 0);
    app.click(format!("tab-{base}"));
    app.type_text("X");
    app.expect_text("X底稿\n");
    app.click(format!("tab-cls-{base}"));
    expect_modal_prefix(app, "UnsavedClose");
    app.click("uc-disc-hit");
    app.expect_no_modal();
    app.expect_tabs(&["Untitled*"]);
    app.step("discarded edits never reached the file", |app| {
        let disk = app.file("base.md");
        if disk != "底稿\n".as_bytes() {
            app.trace.fail("base.md 仍是原样", String::from_utf8_lossy(&disk).to_string());
        }
    });

    // 关掉最后一页：回到空状态，不崩。
    app.click(format!("tab-cls-{untitled}"));
    expect_modal_prefix(app, "UnsavedClose");
    app.click("uc-disc-hit");
    app.expect_no_modal();
    app.expect_tabs(&[]);
    app.expect_visible("markpure-root");
    // 空状态下点「新建标签页」重新开一页，能打字。
    app.click("tab-new-btn");
    app.expect_tabs(&["Untitled"]);
    app.expect_ui("editor focused after new tab", "caret = 1:1", |ui| ui.caret == Some((1, 1)));
}
