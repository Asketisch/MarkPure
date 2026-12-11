//! 输入原语：直接分发原生事件，走应用真实的事件处理链。
//!
//! 这里**不**用 gpui-kit 的 `TestWindowExt::press` / `input`：它们走
//! `dispatch_keystroke`，在按键监听器没有阻止传播时会再调一次输入处理器的
//! `dispatch_input`。MarkPure 的 `handle_key_down` 自己插入字符且不阻止传播，
//! 走那条路径同一个字符会被插两次。原生 `KeyDown` / `KeyUp` 才是真实平台
//! 交给窗口的东西。

use std::path::Path;
use std::time::{Duration, Instant};

use gpui_kit::{
    App, ElementId, ElementInputHandler, Keystroke, KeyDownEvent, KeyUpEvent,
    Modifiers, Window, test::{TestInput, TestWindowExt as _},
};
use markpure::commands_exec::{execute_app_command, open_path_in_manager};
use mt_core::keymap::load_keybindings;
use mp_editor::AppCommand;

use super::app::E2eApp;

impl E2eApp {
    /// 打开工作区内的文件：与拖入文件、快速切换器、`:e` 同一入口。
    pub fn open(&mut self, rel: impl AsRef<Path>) -> &mut Self {
        let path = self.abs(&rel);
        let shown = display_path(&path, &self.root);
        self.step(format!("open {shown}"), |app| {
            app.update_entity(|win, window, cx| open_path_in_manager(win, &path, window, cx));
        })
    }

    /// 执行一条应用命令：与菜单、命令面板同一入口。
    pub fn command(&mut self, cmd: AppCommand) -> &mut Self {
        self.step(format!("command {cmd:?}"), |app| {
            app.update_entity(|win, window, cx| execute_app_command(win, cmd, window, cx));
        })
    }

    /// 点击根元素让编辑器获得键盘焦点——等同真实用户打开窗口后先点一下正文。
    /// 应用要求 `focus_handle.is_focused(window)` 才处理按键。
    pub fn focus_editor(&mut self) -> &mut Self {
        self.step("focus editor (click wysiwyg stage)", |app| {
            app.with_raw(|window, cx| {
                if window.try_find("wysiwyg-stage").is_some() {
                    window.click("wysiwyg-stage", cx);
                } else {
                    // 无文档可点时退回点击根元素。
                    window.click("markpure-root", cx);
                }
            });
            let focused = app.read(|win, window| win.focus_handle.is_focused(window));
            if !focused {
                app.trace.fail("editor focused after click", "focus_handle is not focused");
            }
        })
    }

    /// 左键点击一个已注册（`.test_support()`）的元素，走真实命中测试。
    pub fn click(&mut self, id: impl Into<ElementId>) -> &mut Self {
        let id = id.into();
        self.step(format!("click {id:?}"), |app| {
            app.with_raw(|window, cx| window.click(id.clone(), cx));
        })
    }

    pub fn right_click(&mut self, id: impl Into<ElementId>) -> &mut Self {
        let id = id.into();
        self.step(format!("right_click {id:?}"), |app| {
            app.with_raw(|window, cx| window.right_click(id.clone(), cx));
        })
    }

    pub fn double_click(&mut self, id: impl Into<ElementId>) -> &mut Self {
        let id = id.into();
        self.step(format!("double_click {id:?}"), |app| {
            app.with_raw(|window, cx| window.double_click(id.clone(), cx));
        })
    }

    pub fn hover(&mut self, id: impl Into<ElementId>) -> &mut Self {
        let id = id.into();
        self.step(format!("hover {id:?}"), |app| {
            app.with_raw(|window, cx| window.hover(id.clone(), cx));
        })
    }

    /// 按一个键：`"enter"`、`"escape"`、`"left"`、`"cmd-s"`、`"shift-down"`。
    /// 多个组合用空格分隔，逐个按下：`press("shift-left shift-left")`。
    ///
    /// 单个可打印字符（如 `:`、`0`、`V`）自动带上 `key_char`——vim 分派靠
    /// `key_char` 识别字符键；裸 `Keystroke::parse` 不产生它。修饰组合
    /// （`cmd-s`、`shift-left`）仍走 `Keystroke::parse`。
    pub fn press(&mut self, key: &str) -> &mut Self {
        let combos: Vec<String> = key.split_whitespace().map(String::from).collect();
        self.step(format!("press {key}"), |app| {
            app.with_raw(|window, cx| {
                for combo in &combos {
                    let keystroke = if let Some(single) = single_char(combo) {
                        char_key(single)
                    } else {
                        parse_key(combo, cx)
                    };
                    raw_key(window, cx, keystroke);
                }
            });
        })
    }

    /// 依次按下一串单字符键：`keys("dd")`、`keys("ciw")`、`keys("$p")`。
    /// 空白字符只是分隔符，不会被按下。
    pub fn keys(&mut self, seq: &str) -> &mut Self {
        self.step(format!("keys {seq:?}"), |app| {
            app.with_raw(|window, cx| {
                for ch in seq.chars().filter(|ch| !ch.is_whitespace()) {
                    raw_key(window, cx, char_key(ch));
                }
            });
        })
    }

    /// 按下某条命令**当前生效**的快捷键：先看用户配置（`keybindings.json`），
    /// 没有再取默认值。改键场景因此走的是用户真正会按的那个组合。
    pub fn accel(&mut self, cmd_id: &str) -> &mut Self {
        let Some(acc) = accelerator_for(cmd_id) else {
            panic!("命令 {cmd_id:?} 没有绑定快捷键");
        };
        let key = markpure::command_registry::to_gpui_accelerator(&acc);
        self.step(format!("accel {cmd_id} [{key}]"), |app| {
            app.with_raw(|window, cx| raw_key(window, cx, parse_key(&key, cx)));
        })
    }

    /// 键盘输入一段文字（模拟逐个按键）。`\n` 当作 Enter、`\t` 当作 Tab，
    /// 与真人敲键盘一致；中文等需要输入法的文字请用 [`E2eApp::ime_commit`]。
    pub fn type_text(&mut self, text: &str) -> &mut Self {
        self.step(format!("type_text {}", preview(text)), |app| {
            app.with_raw(|window, cx| {
                for ch in text.chars() {
                    let key = match ch {
                        '\n' => parse_key("enter", cx),
                        '\t' => parse_key("tab", cx),
                        _ => char_key(ch),
                    };
                    raw_key(window, cx, key);
                }
            });
        })
    }

    /// 输入法提交一段文字：走 `EntityInputHandler::replace_text_in_range`，
    /// 与系统输入法上屏（中文、日文、标注拼音）是同一条路径。
    pub fn ime_commit(&mut self, text: &str) -> &mut Self {
        self.step(format!("ime_commit {}", preview(text)), |app| {
            let entity = app.entity.clone();
            let canvas = app.read(|win, _| win.last_canvas_bounds);
            app.with_raw(|window, cx| {
                let bounds = canvas.unwrap_or_else(|| window.bounds());
                let mut input = TestInput::new(ElementInputHandler::new(bounds, entity.clone()), window);
                input.commit_text(text, cx);
            });
        })
    }

    /// 拨快虚拟时钟：自动保存、防抖这类定时逻辑由此触发，不需要真的等待。
    pub fn advance(&mut self, ms: u64) -> &mut Self {
        self.step(format!("advance {ms}ms"), |app| {
            app.cx.advance_clock(Duration::from_millis(ms));
            app.pump();
        })
    }

    /// 反复「拨 `tick_ms` 虚拟时钟 + 泵一帧」直到条件成立。用于依赖墙钟的事件
    /// （操作系统文件监视的送达延迟）：按条件等待且有上限，不是固定 sleep。
    pub fn wait_until(
        &mut self,
        what: &str,
        tick_ms: u64,
        timeout: Duration,
        mut pred: impl FnMut(&mut Self) -> bool,
    ) -> &mut Self {
        self.step(format!("wait_until {what}"), |app| {
            let deadline = Instant::now() + timeout;
            loop {
                if tick_ms > 0 {
                    app.cx.advance_clock(Duration::from_millis(tick_ms));
                }
                app.pump();
                if pred(app) {
                    return;
                }
                if Instant::now() >= deadline {
                    app.trace.fail(format!("{what}（{timeout:?} 内）"), "到上限时条件仍不成立");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    }
}

/// 命令当前生效的加速器（配置风格，例如 `CmdOrCtrl+S`）。
pub fn accelerator_for(cmd_id: &str) -> Option<String> {
    load_keybindings().into_iter().find(|b| b.id == cmd_id).and_then(|b| b.accelerator)
}

fn parse_key(key: &str, cx: &App) -> Keystroke {
    Keystroke::parse_with_os(key, cx.platform_info().os)
        .unwrap_or_else(|error| panic!("无效的测试按键 {key:?}: {error}"))
}

/// 组合名是单个可打印字符时返回它（`:`、`0`、`V`）；修饰/命名键返回 None。
fn single_char(combo: &str) -> Option<char> {
    let mut chars = combo.chars();
    let (first, rest_empty) = (chars.next(), chars.next().is_none());
    match first {
        Some(ch) if rest_empty && !ch.is_control() => Some(ch),
        _ => None,
    }
}

fn raw_key(window: &mut Window, cx: &mut App, keystroke: Keystroke) {
    use gpui_kit::PlatformInput;
    window.dispatch_event(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
}

/// 一个可打印字符对应的原生按键。大写字母按真实键盘的报法：小写键名 + shift。
fn char_key(ch: char) -> Keystroke {
    let mut keystroke = Keystroke::default();
    if ch.is_ascii_uppercase() {
        keystroke.modifiers = Modifiers { shift: true, ..Default::default() };
        keystroke.key = ch.to_ascii_lowercase().to_string();
    } else {
        keystroke.key = ch.to_string();
    }
    keystroke.key_char = Some(ch.to_string());
    keystroke
}

/// 轨迹里显示的文字：换行、制表符画成符号，过长截断。
fn preview(text: &str) -> String {
    let shown: String = text
        .chars()
        .map(|ch| match ch {
            '\n' => '⏎',
            '\t' => '⇥',
            other => other,
        })
        .collect();
    if shown.chars().count() > 40 {
        let head: String = shown.chars().take(40).collect();
        format!("\"{head}…\"")
    } else {
        format!("\"{shown}\"")
    }
}

fn display_path(path: &Path, root: &Path) -> String {
    path.strip_prefix(root).map(|p| p.display().to_string()).unwrap_or_else(|_| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uppercase_letters_report_shift_plus_lowercase_key() {
        let k = char_key('H');
        assert!(k.modifiers.shift);
        assert_eq!(k.key, "h");
        assert_eq!(k.key_char.as_deref(), Some("H"));
    }

    #[test]
    fn other_characters_are_their_own_key() {
        let k = char_key('你');
        assert!(!k.modifiers.shift);
        assert_eq!(k.key, "你");
        assert_eq!(k.key_char.as_deref(), Some("你"));
    }

    #[test]
    fn preview_draws_newlines_and_truncates() {
        assert_eq!(preview("a\nb\tc"), "\"a⏎b⇥c\"");
        // 长文本：截到 40 字符并追加省略号（引号在外）。
        let p = preview(&"x".repeat(80));
        assert!(p.contains('…'), "长文本应带省略号: {p}");
        assert!(p.chars().count() <= 43, "预览应截断: {p}");
    }
}
