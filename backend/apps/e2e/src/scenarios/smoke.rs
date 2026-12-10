//! smoke 组：驱动器自身的最小闭环——启动、输入、保存、截图、导出接缝。
//! 这一组红，先怀疑驱动器而不是应用。

use crate::support::app::{E2eApp, Setup};

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "smoke/boot_and_render", group: "smoke", setup: boot_default(), run: boot_and_render },
        crate::Scenario { id: "smoke/type_and_save", group: "smoke", setup: boot_default(), run: type_and_save },
    ]
}

/// 应用能启动、文档能渲染出真实像素。
fn boot_and_render(app: &mut E2eApp) {
    if !app.shots {
        app.note("本平台没有离屏渲染器，此场景退化为仅验证启动");
        return;
    }
    app.step("boot renders a frame", |app| {
        let Some(frame) = app.capture() else {
            app.trace.fail("a rendered frame", "capture_screenshot returned None");
        };
        let nonzero = frame.raw.chunks(4).filter(|px| px[3] > 0).count();
        if nonzero == 0 {
            app.trace.fail("at least one opaque pixel", format!("{}x{} frame is fully transparent", frame.width, frame.height));
        }
    });
}

/// 敲键盘 → 文档变化 → 保存 → 磁盘字节一致。这是所有编辑场景的地基。
///
/// 行内格式走应用真实工作流：先选中文本再按 `format.italic` 快捷键，
/// 与真人用这个编辑器打字一致（`*` 是对称配对字符，裸敲会在光标处
/// 自动补全，见 `live_ops::insert_text_with_options`）。
fn type_and_save(app: &mut E2eApp) {
    // 新建文档（FileNew 与 ⌘N / 菜单同一入口），再聚焦画布输入。
    app.command(mp_editor::AppCommand::FileNew);
    app.focus_editor();
    app.type_text("# Hello MarkPure");
    app.press("enter");
    app.type_text("Some ");
    app.type_text("body");
    // 选中刚输入的词再切斜体：真实工作流 = shift+方向键选区 → ⌘I。
    // toggle_inline_wrap 无选区时只插入标记字符，这是应用的真实语义。
    app.press("shift-left shift-left shift-left shift-left");
    app.accel("format.italic");
    app.press("end");
    app.type_text(" text.");
    app.expect_text("# Hello MarkPure\nSome *body* text.");
    app.expect_dirty(true);

    // 另存为：走应用真实的保存路径（对话框接缝在 src 里已拆出）。
    // 注意：另存为不创建父目录（与真实行为一致），先放到工作区根。
    let dest = app.abs("hello.md");
    let cfg = app.cfg();
    app.step("save as hello.md", |app| {
        app.with_win(|win, _, _| {
            let _ = markpure::commands_exec::save_active_tab_as(win, &dest, &cfg, markpure::state_types::now_ms());
        });
    });
    // lint_on_save 默认关（基线配置），保存不追加尾换行——以真实字节为准。
    app.expect_file_str("hello.md", "# Hello MarkPure\nSome *body* text.");
    app.expect_dirty(false);
}

impl crate::support::app::E2eApp {
    /// 当前生效配置（驱动器启动时读入的那份；场景改配置请走应用本身）。
    pub fn cfg(&mut self) -> mt_core::config::AppConfig {
        self.read(|win, _| win.config.clone())
    }
}
