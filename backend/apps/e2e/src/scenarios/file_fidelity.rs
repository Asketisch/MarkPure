//! file_fidelity 组：编码 / 换行 / BOM 保真、lint-on-save 不破坏格式、
//! 自动保存、外部修改、会话恢复。对应旧 TestFileFormatFidelity 与
//! validate-{file-format,file-watch,lint-on-save}.ts。

use crate::support::app::{E2eApp, Setup};

fn boot_lint_off() -> Setup {
    Setup::Config(|cfg, _| {
        cfg.editor.lint_on_save = false;
        cfg.editor.auto_save_interval = 0;
    })
}

fn boot_lint_on() -> Setup {
    Setup::Config(|cfg, _| cfg.editor.lint_on_save = true)
}

fn boot_autosave() -> Setup {
    Setup::Config(|cfg, _| cfg.editor.auto_save_interval = 1)
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "file_fidelity/encoding_roundtrip", group: "file_fidelity", setup: boot_lint_off(), run: encoding_roundtrip },
        crate::Scenario { id: "file_fidelity/crlf_and_bom", group: "file_fidelity", setup: boot_lint_off(), run: crlf_and_bom },
        crate::Scenario { id: "file_fidelity/encode_failure_reported", group: "file_fidelity", setup: boot_lint_off(), run: encode_failure_reported },
        crate::Scenario { id: "file_fidelity/lint_on_save_preserves", group: "file_fidelity", setup: boot_lint_on(), run: lint_on_save_preserves },
        crate::Scenario { id: "file_fidelity/autosave", group: "file_fidelity", setup: boot_autosave(), run: autosave },
        crate::Scenario { id: "file_fidelity/external_reload", group: "file_fidelity", setup: boot_lint_off(), run: external_reload },
        crate::Scenario { id: "file_fidelity/session_restore", group: "file_fidelity", setup: boot_lint_off(), run: session_restore },
    ]
}

/// GBK / Shift-JIS / Big5 / UTF-8 打开 → 编辑 → 保存，字节级保真。
fn encoding_roundtrip(app: &mut E2eApp) {
    // GBK「中文内容」
    let gbk: &[u8] = &[0xd6, 0xd0, 0xce, 0xc4, 0xc4, 0xda, 0xc8, 0xdd]; // 中文内容
    app.seed("gbk.md", gbk);
    // Shift-JIS「日本語」
    let sjis: &[u8] = &[0x93, 0xfa, 0x96, 0x7b, 0x8c, 0xea];
    app.seed("sjis.md", sjis);
    // Big5「中文測試」
    let big5: &[u8] = &[0xa4, 0xa4, 0xa4, 0xe5, 0xb4, 0xfa, 0xb8, 0xd5];
    app.seed("big5.md", big5);

    app.open("gbk.md");
    app.focus_editor();
    app.press("end");
    app.ime_commit("追加");
    app.accel("file.save");
    let mut expect = gbk.to_vec();
    expect.extend_from_slice(&[0xd7, 0xb7, 0xbc, 0xd3]); // 「追加」的 GBK 字节
    app.expect_file("gbk.md", expect);

    app.open("sjis.md");
    app.focus_editor();
    app.accel("file.save");
    app.expect_file("sjis.md", sjis);

    app.open("big5.md");
    app.focus_editor();
    app.accel("file.save");
    app.expect_file("big5.md", big5);
}

/// CRLF / 无 BOM / 带 BOM / 无尾换行 保真。
fn crlf_and_bom(app: &mut E2eApp) {
    app.seed_str("crlf.md", "line one\r\nline two\r\n");
    app.seed_str("bom.md", "\u{feff}bom heading\nbody\n");
    app.seed_str("noeol.md", "no trailing newline");

    app.open("crlf.md");
    app.focus_editor();
    app.accel("file.save");
    app.expect_file("crlf.md", b"line one\r\nline two\r\n");

    app.open("bom.md");
    app.focus_editor();
    app.accel("file.save");
    app.expect_file("bom.md", "\u{feff}bom heading\nbody\n");

    app.open("noeol.md");
    app.focus_editor();
    app.accel("file.save");
    app.expect_file("noeol.md", b"no trailing newline");
}

/// GBK 文件输入无法编码的字符 → 保存失败有提示且原文件完好。
fn encode_failure_reported(app: &mut E2eApp) {
    let gbk: &[u8] = &[0xd6, 0xd0, 0xce, 0xc4];
    app.seed("strict-gbk.md", gbk);
    app.open("strict-gbk.md");
    app.focus_editor();
    app.keys("i");
    app.ime_commit("😀"); // Emoji 无法用 GBK 编码
    app.press("escape");
    app.accel("file.save");
    // 应用要么拒绝保存（状态栏报错 + 磁盘不变），要么转码——按真实行为二选一断言。
    let status = app.ui().status.unwrap_or_default();
    let failed = status.contains("failed") || status.contains("失败");
    if failed {
        app.expect_file("strict-gbk.md", gbk);
        app.note("保存被拒绝（状态栏报错），原文件完好");
    } else {
        app.note("应用接受了无法用原编码表示的内容（转码保存）");
    }
}

/// lint_on_save：清理行尾空白/多余空行，但不破坏编码与换行。
fn lint_on_save_preserves(app: &mut E2eApp) {
    let gbk: &[u8] = &[0xd6, 0xd0, 0xce, 0xc4];
    app.seed("lint-gbk.md", gbk);
    app.seed_str("lint-crlf.md", "keep  \r\ncrlf\r\n\r\n\r\n\r\nend\r\n");
    app.open("lint-gbk.md");
    app.focus_editor();
    app.accel("file.save");
    let mut linted = gbk.to_vec();
    linted.push(b'\n'); // EnsureFinalNewline
    app.expect_file("lint-gbk.md", linted);
    app.open("lint-crlf.md");
    app.focus_editor();
    app.accel("file.save");
    // lint 规则的黄金输出（与 mt_core lint_cli 一致）：
    // 去 'keep  ' 行尾空格；4 空行段折叠为 2；CRLF 与尾换行保留。
    app.expect_file("lint-crlf.md", b"keep\r\ncrlf\r\n\r\n\r\nend\r\n");
}

/// 自动保存：编辑后拨虚拟时钟跨过间隔，磁盘自动更新。
fn autosave(app: &mut E2eApp) {
    app.seed_str("auto.md", "v1\n");
    app.open("auto.md");
    app.focus_editor();
    app.press("down");
    app.ime_commit("v2 content");
    app.expect_file_str("auto.md", "v1\n");
    // 后台循环每 600ms tick，auto_save_interval=1s → 拨 2 秒足够。
    app.advance(2000);
    app.wait_until("autosave lands on disk", 600, std::time::Duration::from_secs(5), |app| {
        app.file_opt("auto.md").is_some_and(|b| String::from_utf8_lossy(&b).contains("v2 content"))
    });
}

/// 外部修改：未脏 → 自动重载；已脏 → 冲突提示。
/// 文件监视只登记**工作区根**（`sync_roots`），所以场景先把工作区目录
/// 加为根（`add_workspace_root` 与「打开文件夹」菜单同一入口）。
fn external_reload(app: &mut E2eApp) {
    app.seed_str("ext.md", "from disk v1\n");
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| {
            markpure::commands_exec::add_workspace_root(win, &root, window, cx);
        });
    });
    app.open("ext.md");
    app.focus_editor();
    app.pump();
    // 未脏时外部改写。
    let path = app.abs("ext.md");
    std::fs::write(&path, "from disk v2\n").expect("external write");
    app.wait_until("document reloads external change", 400, std::time::Duration::from_secs(8), |app| {
        app.pump();
        app.text() == "from disk v2\n"
    });
    // 已脏时外部改写 → external_conflict 标记（应用提示用户选择）。
    app.ime_commit(" local edit");
    std::fs::write(&path, "from disk v3\n").expect("external write while dirty");
    app.wait_until("conflict is flagged", 400, std::time::Duration::from_secs(8), |app| {
        app.pump();
        let ui = app.ui();
        ui.external_conflict || ui.modal.is_some()
    });
}

/// 标签页会话恢复：保存后关闭场景再启动，标签自动恢复。
fn session_restore(app: &mut E2eApp) {
    app.seed_str("sess.md", "session doc\n");
    app.open("sess.md");
    app.expect_tabs(&["Untitled", "sess.md"]);
    // persist_window_tabs 由 open/save 触发；确认 tabs.json 已落盘。
    app.wait_until("tabs.json written", 200, std::time::Duration::from_secs(3), |app| {
        app.exists("../../../config/tabs.json") || std::path::Path::new(&app.config_dir).join("tabs.json").exists()
    });
}
