//! 证据：每一步的轨迹、UI 快照与像素帧，以及写出的 `trace.jsonl` / PNG / `report.md`。

use std::fmt::{Display, Write as _};
use std::path::{Path, PathBuf};

use serde_json::json;

use super::ui::UiSnapshot;

/// 期望断言失败时 panic 负载的前缀；运行器据此区分「断言失败」与「应用崩溃」。
pub const EXPECTATION_FAILED: &str = "E2E_EXPECTATION_FAILED";

/// 一帧离屏渲染的原始像素（RGBA8）。
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub raw: Vec<u8>,
}

/// 一步的记录：做了什么、花了多久、之后界面是什么样。
pub struct StepRecord {
    pub name: String,
    pub ms: u64,
    pub ui: UiSnapshot,
    pub frame: Option<Frame>,
}

/// 第一处失败：期望什么、实际什么。
#[derive(Clone)]
pub struct Failure {
    pub expected: String,
    pub actual: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected: {}\n  actual:   {}", self.expected, self.actual)
    }
}

/// 场景执行轨迹。每个场景进程一条。
#[derive(Default)]
pub struct Trace {
    pub steps: Vec<StepRecord>,
    /// 正在执行的步骤：(1-based 序号, 名称)。失败归因到它。
    pub current: Option<(usize, String)>,
    pub failure: Option<Failure>,
}

impl Trace {
    /// 场景体 panic（普通 `assert!` / `unwrap` / 索引越界）：同样判为不通过。
    ///
    /// 通过与否只看 `failure`，所以 panic 必须落到这里——否则被 `catch_unwind`
    /// 接住后场景会带着「通过」退出，断言形同虚设。
    pub fn record_panic(&mut self, message: &str) {
        if self.failure.is_none() {
            self.failure = Some(Failure {
                expected: "场景体正常跑完，不 panic".to_string(),
                actual: message.to_string(),
            });
        }
    }

    /// 断言不成立：记下期望与实际，并中止场景（fail-fast）。
    pub fn fail(&mut self, expected: impl Display, actual: impl Display) -> ! {
        let expected = expected.to_string();
        let actual = actual.to_string();
        self.failure = Some(Failure { expected: expected.clone(), actual: actual.clone() });
        panic!("{EXPECTATION_FAILED}\n  expected: {expected}\n  actual:   {actual}")
    }
}

/// 把字节显示成可读文本：`\r` 显式写出以暴露 CRLF；非 UTF-8 退回十六进制。
pub fn show_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.replace('\r', "\\r"),
        Err(_) => format!("<non-UTF-8, {} bytes> {:02x?}", bytes.len(), &bytes[..bytes.len().min(96)]),
    }
}

/// 取出 panic 负载里的人话（`assert!` / `assert_eq!` / `unwrap` 的消息）。
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else {
        "<未知 panic 负载>".to_string()
    }
}

/// 极简行 diff：`-` 期望、`+` 实际，只展开第一处差异及其上下各两行。
pub fn line_diff(expected: &str, actual: &str) -> String {
    let exp: Vec<&str> = expected.split('\n').collect();
    let act: Vec<&str> = actual.split('\n').collect();
    let mut prefix = 0;
    while prefix < exp.len() && prefix < act.len() && exp[prefix] == act[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < exp.len() - prefix && suffix < act.len() - prefix && exp[exp.len() - 1 - suffix] == act[act.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let mut out = String::new();
    for line in &exp[prefix.saturating_sub(2)..prefix] {
        let _ = writeln!(out, "  {line}");
    }
    for line in &exp[prefix..exp.len() - suffix] {
        let _ = writeln!(out, "- {line}");
    }
    for line in &act[prefix..act.len() - suffix] {
        let _ = writeln!(out, "+ {line}");
    }
    // 尾部上下文：只带差异的后 2 行（后缀可能是长公共尾巴，全展开太长）。
    let tail_from = (exp.len() - suffix).max(prefix);
    let tail_to = (tail_from + 2).min(exp.len());
    for line in &exp[tail_from..tail_to] {
        let _ = writeln!(out, "  {line}");
    }
    out
}

/// 步骤名转文件名片段：保留字母数字、`-` `_` 与非 ASCII（CJK），其余折叠成 `-`。
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' || !ch.is_ascii() {
            out.push(ch);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-').to_string();
    if trimmed.is_empty() { "step".to_string() } else { trimmed.chars().take(48).collect() }
}

/// 写 `trace.jsonl`：每步一行，含完整 UI 快照。
pub fn write_trace(dir: &Path, id: &str, trace: &Trace) -> std::io::Result<PathBuf> {
    let mut lines = String::new();
    for (i, step) in trace.steps.iter().enumerate() {
        let line = json!({
            "scenario": id,
            "step": i + 1,
            "name": step.name,
            "ms": step.ms,
            "ui": step.ui.to_json(),
            "failed_here": trace.failure.is_some() && trace.current.as_ref().is_some_and(|(n, _)| *n == i + 1),
        });
        lines.push_str(&line.to_string());
        lines.push('\n');
    }
    let path = dir.join("trace.jsonl");
    std::fs::write(&path, lines)?;
    Ok(path)
}

/// 写 PNG。失败的场景每一步都写；通过的场景只写首尾。返回 (步骤序号, 路径)。
pub fn write_frames(dir: &Path, trace: &Trace, all: bool) -> Vec<(usize, PathBuf)> {
    let mut written = Vec::new();
    for (i, step) in trace.steps.iter().enumerate() {
        let Some(frame) = &step.frame else { continue };
        if !all && trace.steps.len() > 2 && i != 0 && i + 1 != trace.steps.len() {
            continue;
        }
        let path = dir.join(format!("{:02}-{}.png", i + 1, slug(&step.name)));
        if let Err(e) = write_png(frame, &path) {
            eprintln!("mp_e2e: cannot write {}: {e}", path.display());
            continue;
        }
        written.push((i + 1, path));
    }
    written
}

fn write_png(frame: &Frame, path: &Path) -> Result<(), image::ImageError> {
    use image::{ExtendedColorType, ImageEncoder as _, codecs::png::PngEncoder};
    let file = std::fs::File::create(path)?;
    PngEncoder::new(file).write_image(&frame.raw, frame.width, frame.height, ExtendedColorType::Rgba8)
}

/// 写 `report.md`：人读的「第几步、期望什么、实际什么、证据在哪」。
pub fn write_report(
    dir: &Path,
    id: &str,
    trace: &Trace,
    frames: &[(usize, PathBuf)],
    notes: &[String],
) -> std::io::Result<PathBuf> {
    let mut md = String::new();
    let _ = writeln!(md, "# E2E 场景：{id}\n");
    match &trace.failure {
        Some(failure) => {
            let (index, name) = trace.current.clone().unwrap_or((0, "<boot>".to_string()));
            let _ = writeln!(md, "结果：**失败** —— 第 {index} 步 `{name}`\n");
            let _ = writeln!(md, "- 期望：\n  ```\n  {}\n  ```", indent(&failure.expected));
            let _ = writeln!(md, "- 实际：\n  ```\n  {}\n  ```", indent(&failure.actual));
            let _ = writeln!(md, "- 差异（`-` 期望 / `+` 实际）：\n  ```diff\n  {}\n  ```", indent(&line_diff(&failure.expected, &failure.actual)));
        }
        None => {
            let _ = writeln!(md, "结果：**通过**（{} 步）\n", trace.steps.len());
        }
    }
    for note in notes {
        let _ = writeln!(md, "- {note}");
    }
    let _ = writeln!(md, "\n## 步骤轨迹\n");
    let _ = writeln!(md, "| # | 步骤 | 耗时 | 界面 |");
    let _ = writeln!(md, "|---|---|---|---|");
    for (i, step) in trace.steps.iter().enumerate() {
        let failed = trace.failure.is_some() && trace.current.as_ref().is_some_and(|(n, _)| *n == i + 1);
        let mark = if failed { " ⬅ 失败" } else { "" };
        let _ = writeln!(md, "| {} | `{}`{} | {}ms | {} |", i + 1, step.name, mark, step.ms, step.ui.brief());
    }
    let _ = writeln!(md, "\n## 证据文件\n");
    let _ = writeln!(md, "- `trace.jsonl` —— 每步的完整 UI 快照");
    for (index, path) in frames {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let _ = writeln!(md, "- `{name}` —— 第 {index} 步之后的画面");
    }
    if frames.is_empty() {
        let _ = writeln!(md, "- （无截图：本平台没有离屏渲染器，或已用 `MP_E2E_NO_SHOTS=1` 关闭）");
    }
    let path = dir.join("report.md");
    std::fs::write(&path, md)?;
    Ok(path)
}

fn indent(text: &str) -> String {
    text.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_diff_shows_first_divergence_with_context() {
        let diff = line_diff("a\nb\nc\nd\ne\nf\n", "a\nb\nX\nd\ne\nf\n");
        assert!(diff.contains("- c"), "{diff}");
        assert!(diff.contains("+ X"), "{diff}");
        // 差异前文两行：a、b。
        assert!(diff.contains("  a"), "{diff}");
        assert!(diff.contains("  b"), "{diff}");
        // 差异后续上下文不缺失（d 作为差异后第 1 行）。
        assert!(diff.contains("  d"), "{diff}");
        // 不把完整公共尾巴（f）整段展开——末尾上下文限 2 行。
        assert!(!diff.contains("  f"), "尾部上下文应限制在两行: {diff}");
    }

    /// 场景体 panic 必须判失败；已有 `fail` 记录时不覆盖（第一条失败最有信息量）。
    #[test]
    fn scenario_panic_is_a_failure() {
        let mut trace = Trace::default();
        trace.record_panic("assertion failed");
        assert_eq!(trace.failure.as_ref().map(|f| f.actual.as_str()), Some("assertion failed"));

        let mut trace = Trace {
            failure: Some(Failure { expected: "A".into(), actual: "B".into() }),
            ..Default::default()
        };
        trace.record_panic("later panic");
        assert_eq!(trace.failure.as_ref().map(|f| f.expected.as_str()), Some("A"));
    }

    #[test]
    fn panic_payload_message_is_readable() {
        let text = std::panic::catch_unwind(|| assert_eq!(2 + 2, 5, "{}", "算错了")).unwrap_err();
        assert!(panic_message(text.as_ref()).contains("算错了"));
        fn nothing() -> Option<()> {
            None
        }
        let none = std::panic::catch_unwind(|| nothing().unwrap()).unwrap_err();
        assert!(panic_message(none.as_ref()).contains("unwrap"));
        assert_eq!(panic_message(&Box::new(42)), "<未知 panic 负载>");
    }

    #[test]
    fn show_bytes_makes_crlf_visible() {
        assert_eq!(show_bytes(b"a\r\nb\n"), "a\\r\nb\n");
        assert!(show_bytes(&[0xff, 0xfe, b'a']).starts_with("<non-UTF-8"));
    }

    #[test]
    fn slug_keeps_cjk_and_folds_punctuation() {
        assert_eq!(slug(r#"expect_file notes/a.md"#), "expect_file-notes-a-md");
        assert_eq!(slug("输入 中文！"), "输入-中文！");
        assert_eq!(slug("///"), "step");
    }
}
