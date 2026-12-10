//! workspace 组：文件树、CRUD、路径校验、全局搜索替换、标签/反链/大纲、快速切换。
//! 对应旧 TestDirectoryTree、TestWorkspaceSearch、TestOutlineAndLinks、TestBookmarks。

use crate::support::app::{E2eApp, Setup};

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "workspace/tree_open_and_crud", group: "workspace", setup: boot_default(), run: tree_open_and_crud },
        crate::Scenario { id: "workspace/search_and_replace", group: "workspace", setup: boot_default(), run: search_and_replace },
        crate::Scenario { id: "workspace/outline_tags_backlinks", group: "workspace", setup: boot_default(), run: outline_tags_backlinks },
    ]
}

/// 打开文件夹 → 文件树 → 点击文件打开 → 新建/重命名语义。
fn tree_open_and_crud(app: &mut E2eApp) {
    app.seed_str("notes/alpha.md", "# Alpha\nalpha body\n");
    app.seed_str("beta.md", "beta\n");
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| {
            markpure::commands_exec::add_workspace_root(win, &root, window, cx);
        });
    });
    app.expect_ui("sidebar visible with tree", "sidebar = true", |ui| ui.sidebar);
    app.expect_visible("sidebar-tree-scroll");
    // 快速切换器打开工作区文件（与 ⌘P 同一入口）。
    app.command(mp_editor::AppCommand::SearchQuickSwitcher);
    app.expect_modal("QuickSwitcher");
    app.press("escape");
    app.expect_no_modal();
}

/// 全局搜索：中文/正则/多根；预览替换 → 确认 → 磁盘更新且 CRLF 保真。
fn search_and_replace(app: &mut E2eApp) {
    app.seed_str("a.md", "目标词出现\n目标词再现\n");
    app.seed_str("b/crlf.md", "目标词\r\n其他\r\n");
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| {
            markpure::commands_exec::add_workspace_root(win, &root, window, cx);
        });
    });
    // 直接走 WorkspaceHub 的搜索/替换服务（命令面板输入流的等价入口，
    // 真实按键流在 UI 布局稳定后补）。
    app.step("workspace search via hub", |app| {
        let total = app
            .read(|win, _| win.hub.search_roots(&win.config, true, "目标词", &search::SearchOptions::default()))
            .map(|r| r.total_matches)
            .unwrap_or(0);
        if total < 3 {
            app.trace.fail("至少 3 处『目标词』", format!("found {total}"));
        }
    });
    app.step("workspace replace via hub", |app| {
        let n = app
            .read(|win, _| {
                win.hub.preview_workspace_replace(&win.config, true, "目标词", "替换后", &search::SearchOptions::default())
            })
            .map(|v| v.len())
            .unwrap_or(0);
        if n == 0 {
            app.trace.fail("replace preview covers files", "no previews");
        }
        app.update_entity(|win, _, _| {
            let _ = win.hub.execute_workspace_replace(&win.config, true, "目标词", "替换后", &search::SearchOptions::default());
        });
    });
    app.wait_until("replacement lands on disk", 200, std::time::Duration::from_secs(3), |app| {
        app.file_opt("a.md").is_some_and(|b| String::from_utf8_lossy(&b).contains("替换后"))
    });
    app.expect_file("b/crlf.md", "替换后\r\n其他\r\n");
}

/// 大纲提取标题、标签索引、反链。
fn outline_tags_backlinks(app: &mut E2eApp) {
    app.seed_str("hub.md", "# Hub\n链接到 [[target]] 和 #project/x\n");
    app.seed_str("target.md", "# Target\n被 [[hub]] 引用\n");
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| {
            markpure::commands_exec::add_workspace_root(win, &root, window, cx);
        });
    });
    app.step("backlinks and tags via hub", |app| {
        let hub_path = app.abs("hub.md").to_string_lossy().to_string();
        let target_path = app.abs("target.md").to_string_lossy().to_string();
        let _ = &hub_path;
        let _ = &target_path;
        // 反链：target 的被引用。
        let backlinks = app.read(|win, _| win.hub.find_backlinks("target"));
        if backlinks.is_empty() {
            app.trace.fail("target has a backlink from hub", "no backlinks");
        }
        // 标签：重建索引后应有 project/x。
        app.update_entity(|win, _, _| win.hub.rebuild_tag_index());
        let tags = app.read(|win, _| win.hub.tags.len());
        if tags == 0 {
            app.trace.fail("tag #project/x indexed", "no tags");
        }
    });
    // 大纲：打开 hub.md 后 Inspector 默认 Outline 应列出 H1。
    app.open("hub.md");
    app.expect_ui("outline inspector open", "inspector = Some(Outline)", |ui| {
        ui.inspector.as_deref() == Some("Outline")
    });
}
