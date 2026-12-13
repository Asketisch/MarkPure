//! chrome 组：围绕编辑器的界面流程——查找栏、命令面板、快速切换器、标签页管理
//! （新建 / 切换 / 关闭 / 未保存对话框）、工作区搜索面板、设置弹窗，以及焦点归属
//! （文本框里的快捷键、源码模式下的选区与撤销）。按流程分文件，本文件只放场景目录
//! 与各组共用的辅助函数。

mod find;
mod focus;
mod panels;
mod tabs;

use crate::support::app::{E2eApp, Setup};
use crate::support::ui::id_name;
use gpui_kit::test::TestQueryExt as _;
use mp_editor::AppCommand;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    let scenario = |id: &'static str, run: fn(&mut E2eApp)| crate::Scenario {
        id,
        group: "chrome",
        setup: boot_default(),
        run,
    };
    vec![
        scenario("chrome/find_bar", find::find_bar),
        scenario("chrome/command_palette", find::command_palette),
        scenario("chrome/quick_switcher", tabs::quick_switcher),
        scenario("chrome/tabs_open_switch_close", tabs::tabs_open_switch_close),
        scenario("chrome/unsaved_tab_dialog", tabs::unsaved_tab_dialog),
        scenario("chrome/workspace_search_panel", panels::workspace_search_panel),
        scenario("chrome/settings_modal", panels::settings_modal),
        scenario("chrome/text_field_shortcuts", focus::text_field_shortcuts),
        scenario("chrome/source_pane_drives_formatting", focus::source_pane_drives_formatting),
    ]
}

/// 上一帧登记的、id 以 `prefix` 开头的元素 id。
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

/// 列表里第几项（`prefix-0`、`prefix-1`……）的数量：列表是否被筛空。
fn item_count(app: &mut E2eApp, prefix: &str) -> usize {
    let prefix = format!("{prefix}-");
    rendered_ids(app, &prefix)
        .into_iter()
        .filter(|id| id[prefix.len()..].chars().all(|c| c.is_ascii_digit()))
        .count()
}

fn add_workspace_root(app: &mut E2eApp) {
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| markpure::commands_exec::add_workspace_root(win, &root, window, cx));
    });
}

/// 标签页标题（未保存的带 `*`），以及活动标签页的 id。
fn tabs(app: &mut E2eApp) -> (Vec<String>, String) {
    app.read(|win, _| {
        (
            win.manager.tabs.iter().map(|t| t.document.file_name().to_string()).collect(),
            win.manager.active_tab_id.clone().unwrap_or_default(),
        )
    })
}

/// 启动时的欢迎页是一个标题为「未命名」的干净标签页。流程场景从空标签栏开始：
/// 先把它关掉，之后打开的第一个文件就是第一个标签页。
fn close_welcome(app: &mut E2eApp) {
    app.command(AppCommand::FileCloseTab);
    app.expect_tabs(&[]);
}

/// 活动模态的种类名以 `prefix` 开头（带参数的模态如 `UnsavedClose("tab-2")`）。
fn expect_modal_prefix(app: &mut E2eApp, prefix: &str) {
    let prefix = prefix.to_string();
    app.expect_ui(format!("modal {prefix}*"), format!("modal starts with {prefix:?}"), move |ui| {
        ui.modal.as_deref().is_some_and(|m| m.starts_with(&prefix))
    });
}

fn tab_id(app: &mut E2eApp, index: usize) -> String {
    app.read(|win, _| win.manager.tabs.get(index).map(|t| t.id.clone()).unwrap_or_default())
}
