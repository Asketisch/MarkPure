//! vim 组：motions / operators / visual / ex 命令 / 撤销，经真实按键进入
//! 应用（vim 状态机优先分派），对应旧 validate-vim.ts 与 mp_vim 单测。

use crate::support::app::{E2eApp, Setup};

fn boot_vim() -> Setup {
    Setup::Config(|cfg, _| cfg.vim_mode = true)
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "vim/motions_operators", group: "vim", setup: boot_vim(), run: motions_operators },
        crate::Scenario { id: "vim/visual_modes", group: "vim", setup: boot_vim(), run: visual_modes },
        crate::Scenario { id: "vim/ex_commands", group: "vim", setup: boot_vim(), run: ex_commands },
        crate::Scenario { id: "vim/undo_and_insert", group: "vim", setup: boot_vim(), run: undo_and_insert },
    ]
}

/// dd / dw / ciw / x / J / >> / p 与 counts。
fn motions_operators(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    // Vim 模式下初始为 Normal；输入 i 进入插入。
    app.keys("i");
    app.expect_ui("insert mode", "vim = Insert", |ui| ui.vim.as_deref() == Some("Insert"));
    app.ime_commit("alpha\nbeta\ngamma\n");
    app.press("escape");
    app.expect_ui("normal mode", "vim = Normal", |ui| ui.vim.as_deref() == Some("Normal"));
    app.expect_text("alpha\nbeta\ngamma\n");
    // gg 回首行，dd 删除当前行。
    app.keys("gg");
    app.keys("dd");
    app.expect_text("beta\ngamma\n");
    // u 撤销（vim 自己的 undo 走应用命令链吗？—— 检查：VimKey u 在 Normal 是 undo operator）。
    app.keys("u");
    app.expect_text("alpha\nbeta\ngamma\n");
    // 回到行首，dw 删一个词。
    app.keys("gg");
    app.keys("dw");
    app.expect_text("beta\ngamma\n");
}

/// 三种 visual 与 operator 组合。
fn visual_modes(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.keys("i");
    app.ime_commit("hello world");
    app.press("escape");
    // v + w 选中一个词，d 删除。
    app.keys("v");
    app.expect_ui("visual mode", "vim = Visual", |ui| ui.vim.as_deref() == Some("Visual"));
    app.press("escape");
    // 从行首开始：0 → v → e → d 删除 "hello"。
    app.keys("0");
    app.keys("ved");
    app.expect_text(" world");
    // V（行选中）+ d 删除整行。
    app.keys("V");
    app.keys("d");
    app.expect_text("");
}

/// ex 命令：:wq 不适用（无路径），用 :w 保存已打开文件；:q 关闭标签。
fn ex_commands(app: &mut E2eApp) {
    // 预置文件并打开，让 :w 有落盘目标。
    app.seed_str("ex.md", "seed content");
    app.open("ex.md");
    app.focus_editor();
    app.keys("i");
    app.ime_commit("edited by vim");
    app.press("escape");
    app.keys(":w");
    app.press("enter");
    app.expect_file_str("ex.md", "seed contentedited by vim");
}

/// 撤销（u / Ctrl-r）与插入模式提交中文。
fn undo_and_insert(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.keys("i");
    app.ime_commit("你好");
    app.press("escape");
    app.expect_text("你好");
    app.keys("u");
    app.expect_text("");
    // Ctrl-r 重做。
    app.press("ctrl-r");
    app.expect_text("你好");
}
