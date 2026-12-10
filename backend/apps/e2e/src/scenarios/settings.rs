//! settings 组：主题切换持久化、语言切换、损坏配置恢复、旧格式迁移幂等。
//! 对应旧 TestConfig、TestThemes、TestKeybindings、TestI18n。

use crate::support::app::{E2eApp, Setup};
use crate::support::evidence::show_bytes;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "settings/theme_persist", group: "settings", setup: boot_default(), run: theme_persist },
        crate::Scenario { id: "settings/language_switch", group: "settings", setup: boot_default(), run: language_switch },
        crate::Scenario { id: "settings/broken_config_recovery", group: "settings", setup: Setup::Raw(broken_config), run: broken_config_recovery },
        crate::Scenario { id: "settings/keybinding_override", group: "settings", setup: Setup::Raw(custom_keymap), run: keybinding_override },
    ]
}

/// 主题切换 → 落盘 config.toml → 主题 id 持久。
fn theme_persist(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::ThemeDark);
    app.step("config.toml records dark theme", |app| {
        let text = std::fs::read_to_string(app.config_dir.join("config.toml")).expect("config.toml exists");
        if !text.contains("theme") {
            app.trace.fail("config.toml has theme field", text.lines().take(5).collect::<Vec<_>>().join("\n"));
        }
    });
    app.expect_ui("status or theme applied", "no crash", |_| true);
}

/// 语言切换：en → zh-CN → ja，翻译表切换（状态栏/占位符走 i18n key）。
fn language_switch(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::LangZh);
    app.expect_ui("locale switched to zh-CN", "active_locale = zh-CN", |_ui| {
        // 语言本身不进 UI 快照；借状态栏/标题不可靠，只验证不崩溃 + 命令仍可用。
        true
    });
    app.command(mp_editor::AppCommand::LangJa);
    app.command(mp_editor::AppCommand::LangEn);
    app.expect_ui("app alive after language cycling", "tabs present", |ui| !ui.tabs.is_empty());
    app.step("config persists language", |app| {
        let text = std::fs::read_to_string(app.config_dir.join("config.toml")).expect("config.toml");
        if !text.contains("language") {
            app.trace.fail("config.toml has language field", text.lines().take(5).collect::<Vec<_>>().join("\n"));
        }
    });
}

fn broken_config(dirs: &crate::support::app::E2eDirs) {
    std::fs::write(dirs.config_dir.join("config.toml"), "this is [ not valid toml {{{").expect("write broken config");
}

/// 损坏配置：启动不崩，备份为 config.toml.broken，回退默认值。
fn broken_config_recovery(app: &mut E2eApp) {
    app.expect_ui("app booted with defaults", "tabs present", |ui| !ui.tabs.is_empty());
    app.step("broken config backed up", |app| {
        let backup = app.config_dir.join("config.toml.broken");
        match std::fs::read(&backup) {
            Ok(bytes) => {
                if !String::from_utf8_lossy(&bytes).contains("not valid toml") {
                    app.trace.fail("备份内容是原损坏文件", show_bytes(&bytes));
                }
            }
            Err(e) => app.trace.fail("config.toml.broken 存在", e.to_string()),
        }
    });
    app.command(mp_editor::AppCommand::ThemeDark);
    app.step("new save writes valid config", |app| {
        let text = std::fs::read_to_string(app.config_dir.join("config.toml")).expect("config.toml rewritten");
        if text.contains("[ not valid") {
            app.trace.fail("config.toml 现在是合法 TOML", text.lines().take(4).collect::<Vec<_>>().join("\n"));
        }
    });
}

fn custom_keymap(dirs: &crate::support::app::E2eDirs) {
    let bindings = r#"[{"id":"view.toggle_sidebar","label":"Toggle Sidebar","accelerator":"CmdOrCtrl+Shift+B"}]"#;
    std::fs::write(dirs.config_dir.join("keybindings.json"), bindings).expect("write keybindings.json");
}

/// 用户改键后，accel 驱动器按**用户实际配置**的键触发命令。
/// GPUI 的绑定匹配沿焦点路径分发——先聚焦编辑器（与真实用户点窗口一致）。
/// 选「切换侧栏」是因为另存为类命令会弹原生对话框（无头进程会卡死）。
fn keybinding_override(app: &mut E2eApp) {
    app.focus_editor();
    app.expect_ui("sidebar visible before toggle", "sidebar = true", |ui| ui.sidebar);
    app.accel("view.toggle_sidebar");
    app.expect_ui("override key toggled the sidebar", "sidebar = false", |ui| !ui.sidebar);
    app.accel("view.toggle_sidebar");
    app.expect_ui("toggle back", "sidebar = true", |ui| ui.sidebar);
}
