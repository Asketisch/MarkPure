//! 断言：只看磁盘字节与用户能观察到的界面状态。
//!
//! 每个断言都是轨迹里的一步；不成立时 fail-fast，运行器把它归因到该步并
//! 在 `report.md` 里并排给出期望与实际。

use std::fmt::Display;
use std::path::{Path, PathBuf};

use super::app::E2eApp;
use super::evidence::show_bytes;
use super::ui::UiSnapshot;

impl E2eApp {
    /// 在工作区里放一个文件：场景的前置条件，等同用户事先准备好文件。
    /// 父目录不存在会自动创建。
    pub fn seed(&mut self, rel: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> &mut Self {
        let path = self.abs(rel);
        let shown = self.show(&path);
        let bytes = bytes.as_ref().to_vec();
        self.step(format!("seed {shown} ({} bytes)", bytes.len()), move |_| {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("create parent dir");
            }
            std::fs::write(&path, bytes).expect("seed file");
        })
    }

    pub fn seed_str(&mut self, rel: impl AsRef<Path>, text: &str) -> &mut Self {
        self.seed(rel, text.as_bytes())
    }

    /// 磁盘上的字节——最终真相。文件不存在属于场景自身写错了，直接 panic。
    pub fn file(&mut self, rel: impl AsRef<Path>) -> Vec<u8> {
        let path = self.abs(rel);
        std::fs::read(&path).unwrap_or_else(|e| panic!("读不到 {}：{e}", path.display()))
    }

    pub fn file_opt(&mut self, rel: impl AsRef<Path>) -> Option<Vec<u8>> {
        let path = self.abs(rel);
        std::fs::read(path).ok()
    }

    pub fn exists(&mut self, rel: impl AsRef<Path>) -> bool {
        self.abs(rel).exists()
    }

    /// 当前文档的文本（未保存时与磁盘不同）。
    pub fn text(&mut self) -> String {
        self.read(|win, _| {
            win.manager.active_tab().map(|t| t.document.text_normalized()).unwrap_or_default()
        })
    }

    /// 磁盘文件必须逐字节等于 `expected`。
    pub fn expect_file(&mut self, rel: impl AsRef<Path>, expected: impl AsRef<[u8]>) -> &mut Self {
        let rel = rel.as_ref().to_path_buf();
        let shown = rel.display().to_string();
        let expected = expected.as_ref().to_vec();
        self.step(format!("expect_file {shown}"), move |app| {
            let actual = app.file_opt(&rel).unwrap_or_else(|| {
                app.trace.fail(format!("file {shown} exists"), "file does not exist")
            });
            if actual != expected {
                app.trace.fail(show_bytes(&expected), show_bytes(&actual));
            }
        })
    }

    pub fn expect_file_str(&mut self, rel: impl AsRef<Path>, expected: &str) -> &mut Self {
        self.expect_file(rel, expected.as_bytes())
    }

    pub fn expect_file_absent(&mut self, rel: impl AsRef<Path>) -> &mut Self {
        let path = self.abs(rel);
        let shown = self.show(&path);
        self.step(format!("expect_file_absent {shown}"), move |app| {
            if let Some(actual) = app.file_opt(&path) {
                app.trace.fail("file does not exist", show_bytes(&actual));
            }
        })
    }

    /// 当前文档的文本必须恰好等于 `expected`。
    pub fn expect_text(&mut self, expected: &str) -> &mut Self {
        let expected = expected.to_string();
        self.step("expect_text", move |app| {
            let actual = app.text();
            if actual != expected {
                app.trace.fail(show_bytes(expected.as_bytes()), show_bytes(actual.as_bytes()));
            }
        })
    }

    /// 当前文档包含 `needle`（适合只关心某一段的长文档）。
    pub fn expect_text_contains(&mut self, needle: &str) -> &mut Self {
        let needle = needle.to_string();
        self.step(format!("expect_text_contains {needle:?}"), move |app| {
            let actual = app.text();
            if !actual.contains(&needle) {
                app.trace.fail(format!("document contains {needle:?}"), show_bytes(actual.as_bytes()));
            }
        })
    }

    /// 状态栏文案包含 `needle`。
    pub fn expect_status(&mut self, needle: &str) -> &mut Self {
        let needle = needle.to_string();
        self.step(format!("expect_status {needle:?}"), move |app| {
            let actual = app.ui().status.unwrap_or_default();
            if !actual.contains(&needle) {
                app.trace.fail(format!("status contains {needle:?}"), format!("status = {actual:?}"));
            }
        })
    }

    pub fn expect_modal(&mut self, name: &str) -> &mut Self {
        self.expect_ui(
            format!("modal is {name}"),
            format!("modal = {name}"),
            move |ui| ui.modal.as_deref().is_some_and(|m| m.starts_with(name)),
        )
    }

    pub fn expect_no_modal(&mut self) -> &mut Self {
        self.expect_ui("no modal open", "modal = None", |ui| ui.modal.is_none())
    }

    /// 标签页标题（含未保存标记 `*`）必须恰好是这个序列。
    pub fn expect_tabs(&mut self, tabs: &[&str]) -> &mut Self {
        let expected = tabs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        self.expect_ui(
            format!("tabs = {tabs:?}"),
            format!("tabs = {expected:?}"),
            move |ui| ui.tabs == expected,
        )
    }

    /// 光标在 (行, 列)，1-based。
    pub fn expect_caret(&mut self, line: usize, col: usize) -> &mut Self {
        self.expect_ui(
            format!("caret at {line}:{col}"),
            format!("caret = {line}:{col}"),
            move |ui| ui.caret == Some((line, col)),
        )
    }

    pub fn expect_dirty(&mut self, dirty: bool) -> &mut Self {
        self.expect_ui(format!("document dirty = {dirty}"), format!("dirty = {dirty}"), move |ui| {
            ui.dirty == dirty
        })
    }

    /// 元素已注册且在当前帧可见。
    pub fn expect_visible(&mut self, id: &str) -> &mut Self {
        let id = id.to_string();
        self.expect_ui(
            format!("element {id:?} is visible"),
            format!("observed contains {id:?}"),
            move |ui| ui.observed.iter().any(|o| o == &id),
        )
    }

    /// 任意界面性质。`what` 说人话，`expected` 是不成立时并排展示的期望。
    pub fn expect_ui(
        &mut self,
        what: impl Into<String>,
        expected: impl Display,
        pred: impl FnOnce(&UiSnapshot) -> bool,
    ) -> &mut Self {
        let what = what.into();
        let expected = expected.to_string();
        self.step(format!("expect {what}"), move |app| {
            let ui = app.ui();
            if !pred(&ui) {
                app.trace.fail(expected, ui.brief());
            }
        })
    }

    fn show(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| path.display().to_string())
    }

    /// 证据目录里的一个输出路径（导出产物等放这里，运行后可查看）。
    pub fn out(&self, name: &str) -> PathBuf {
        self.artifacts.join("out").join(name)
    }
}
