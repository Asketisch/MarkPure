//! 诊断探针：交互语义不确定时，先用这里做最小复现，拿到直接证据。
//! `MARKPURE_CONFIG_DIR=… ./target/debug/mp_e2e --child probe/selection` 单独运行；
//! stdout 打印原始观察。保持探针针对当前正在诊断的问题；问题关闭后就地精简。

use crate::support::app::{E2eApp, Setup};

pub fn all() -> Vec<crate::Scenario> {
    vec![crate::Scenario {
        id: "probe/selection",
        group: "probe",
        setup: Setup::Raw(|dirs| {
            let bindings = r#"[{"id":"view.toggle_sidebar","label":"Toggle Sidebar","accelerator":"CmdOrCtrl+Shift+B"}]"#;
            std::fs::write(dirs.config_dir.join("keybindings.json"), bindings).expect("write keybindings");
        }),
        run,
    }]
}

fn dump(app: &mut E2eApp, label: &str) {
    app.step(format!("dump {label}"), |app| {
        let modal = app.read(|win, _| {
            format!(
                "modal={:?} sidebar={}",
                win.active_modal.as_ref().map(|m| format!("{m:?}")),
                win.show_sidebar
            )
        });
        println!("{label}: {modal}");
    });
}

fn run(app: &mut E2eApp) {
    // 复现：QuickSwitcher 打开后 Escape 能否关闭。
    app.seed_str("qs.md", "quick switcher doc\n");
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| {
            markpure::commands_exec::add_workspace_root(win, &root, window, cx);
        });
    });
    dump(app, "boot");
    app.focus_editor();
    app.step("dump keybindings", |app| {
        let kb = app.read(|win, _| win.keybindings.clone());
        for b in kb.iter().filter(|b| b.id.contains("sidebar") || b.id == "file.save") {
            println!("binding: {} -> {:?}", b.id, b.accelerator);
        }
    });
    // 对照 1：默认键 cmd-b（静态绑定路径），焦点在编辑器。
    app.step("press default cmd-b", |app| {
        app.with_raw(|window, cx| raw_dispatch(window, cx, "cmd-b"));
    });
    dump(app, "after default cmd-b");
    // 对照 2：用户覆盖键 cmd-shift-b（用户绑定路径）。
    app.step("press user cmd-shift-b", |app| {
        app.with_raw(|window, cx| raw_dispatch(window, cx, "cmd-shift-b"));
    });
    dump(app, "after user cmd-shift-b");
}

fn raw_dispatch(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App, key: &str) {
    use gpui_kit::{KeyDownEvent, KeyUpEvent, PlatformInput};
    let ks = gpui_kit::Keystroke::parse_with_os(key, cx.platform_info().os).expect("parse");
    window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent { keystroke: ks.clone(), is_held: false, prefer_character_input: false }), cx);
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
}
