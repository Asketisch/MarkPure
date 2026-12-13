//! `mp_e2e` —— MarkPure 端到端测试驱动器。
//!
//! 用法：
//!
//! ```text
//! mp_e2e                 # 跑全部场景（每场景一个子进程）
//! mp_e2e smoke           # 只跑 id 含 "smoke" 的场景
//! mp_e2e --list          # 列出场景
//! mp_e2e --child <id>    # 内部：以场景进程身份执行（运行器自动调用）
//! ```
//!
//! 隔离：`MARKPURE_CONFIG_DIR` 是进程级环境变量（读取点散落在应用各处），
//! 因此每个场景由父进程 fork 出独立子进程，注入各自的临时配置目录与
//! 工作区——与旧 `test_backend.py` 的做法一致，场景之间互不污染。
//!
//! 场景在无头 GPUI 上下文里驱动**真实的** `MarkPureWindow`：真实事件分发、
//! 真实文本整形，有离屏渲染器的平台（macOS / Linux）还能抓真实像素作证据。
//! Windows 没有无头渲染器，场景仍可运行，只是没有截图。

mod scenarios;
mod support;

use std::io::Write as _;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use support::app::{E2eApp, Setup};

/// 一个场景：id（也用于过滤与证据目录名）、启动前的配置准备、执行体。
pub struct Scenario {
    pub id: &'static str,
    pub group: &'static str,
    pub setup: Setup,
    pub run: fn(&mut E2eApp),
}

fn catalog() -> Vec<Scenario> {
    let mut all = Vec::new();
    all.extend(scenarios::smoke::all());
    all.extend(scenarios::editing::all());
    all.extend(scenarios::vim::all());
    all.extend(scenarios::file_fidelity::all());
    all.extend(scenarios::workspace::all());
    all.extend(scenarios::export::all());
    all.extend(scenarios::settings::all());
    all.extend(scenarios::views::all());
    all.extend(scenarios::mouse::all());
    all.extend(scenarios::blocks::all());
    all.extend(scenarios::chrome::all());
    all.extend(scenarios::flows::all());
    all.extend(scenarios::probe::all());
    all
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--child") => run_child(&args[1]),
        Some("--list") => {
            for scenario in catalog() {
                println!("{:<44} [{}]", scenario.id, scenario.group);
            }
            ExitCode::SUCCESS
        }
        _ => run_parent(args.iter().map(String::as_str).collect()),
    }
}

/// 父进程：逐场景拉起子进程、收集结果、打印摘要。
fn run_parent(filter: Vec<&str>) -> ExitCode {
    let all = catalog();
    let selected: Vec<_> = all
        .iter()
        .filter(|s| filter.is_empty() || filter.iter().any(|f| s.id.contains(f) || s.group == *f))
        .collect();
    if selected.is_empty() {
        eprintln!("没有匹配 {filter:?} 的场景。用 `mp_e2e --list` 查看。");
        return ExitCode::FAILURE;
    }

    let exe = std::env::current_exe().expect("current exe");
    let started = Instant::now();
    let mut results = Vec::new();
    for scenario in &selected {
        print!("{:<44} ", scenario.id);
        let _ = std::io::stdout().flush();
        let began = Instant::now();
        let outcome = spawn_child(&exe, scenario.id);
        let label = match &outcome {
            ChildOutcome::Passed => "ok",
            ChildOutcome::Failed { .. } => "FAIL",
            ChildOutcome::Crashed { .. } => "CRASH",
        };
        println!("{label} ({:.1}s)", began.elapsed().as_secs_f32());
        results.push((scenario.id, scenario.group, outcome));
    }

    let passed = results.iter().filter(|(_, _, o)| matches!(o, ChildOutcome::Passed)).count();
    println!("\n{} / {} 个场景通过（{:.1}s）", passed, results.len(), started.elapsed().as_secs_f32());
    for (id, _, outcome) in &results {
        match outcome {
            ChildOutcome::Passed => {}
            ChildOutcome::Failed { report } => println!("  FAIL    {id}\n          {report}"),
            ChildOutcome::Crashed { stderr } => {
                println!("  CRASH   {id}（场景进程异常退出，未产出报告）");
                let tail = stderr.lines().rev().take(12).collect::<Vec<_>>();
                for line in tail.into_iter().rev() {
                    println!("          {line}");
                }
            }
        }
    }
    println!("证据目录：target/e2e/<场景id>/  （trace.jsonl、*.png、report.md）");
    if passed == results.len() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

enum ChildOutcome {
    Passed,
    /// 场景完整跑完但断言失败；携带 `report.md` 路径。
    Failed { report: String },
    /// 子进程异常退出（panic、abort、被信号杀死）。
    Crashed { stderr: String },
}

fn spawn_child(exe: &std::path::Path, id: &str) -> ChildOutcome {
    // 每个场景独立进程 + 独立配置目录：MARKPURE_CONFIG_DIR 是进程级环境变量，
    // 场景之间（以及与用户真实配置）互不污染。
    let config_dir = format!("target/e2e/{id}/config");
    let mut child = Command::new(exe)
        .arg("--child")
        .arg(id)
        .env("MARKPURE_CONFIG_DIR", &config_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn scenario child");
    // 场景硬上限：卡死的场景必须在 CI 超时之前自己失败。性能探针一轮要跑三档规模，
    // 给它放宽。
    let limit = std::env::var("MP_E2E_SCENE_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
    let deadline = Duration::from_secs(limit);
    let began = Instant::now();
    let mut stderr = String::new();
    loop {
        match child.try_wait().expect("poll child") {
            Some(status) if status.success() => return ChildOutcome::Passed,
            Some(status) => {
                if let Ok(text) = std::fs::read_to_string(format!("target/e2e/{id}/report.md"))
                    && let Some(head) = text.lines().find(|l| l.starts_with("# "))
                {
                    return ChildOutcome::Failed { report: head.trim_start_matches("# ").to_string() };
                }
                use std::io::Read as _;
                let _ = child.stderr.take().map(|mut s| s.read_to_string(&mut stderr));
                if stderr.is_empty() {
                    stderr = format!("exit status: {status}");
                }
                return ChildOutcome::Crashed { stderr };
            }
            None if began.elapsed() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return ChildOutcome::Crashed { stderr: format!("场景超过 {deadline:?} 上限，已被终止") };
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// 子进程：真正执行一个场景。
fn run_child(id: &str) -> ExitCode {
    let scenario = catalog().into_iter().find(|s| s.id == id).unwrap_or_else(|| {
        eprintln!("未知场景 {id}");
        std::process::exit(2);
    });
    let mut app = E2eApp::boot_with(id, scenario.setup);
    let notes = Vec::new();
    let began = Instant::now();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        (scenario.run)(&mut app);
    }));

    // `trace.fail` 自己也 panic（已记进 trace）；此外的 panic 是场景体里的普通
    // `assert!` / `unwrap` 失败，同样判不通过，否则场景会带着「通过」退出。
    if let Err(payload) = &outcome
        && app.trace.failure.is_none()
    {
        app.trace.record_panic(&support::evidence::panic_message(payload.as_ref()));
    }
    let (ok, _report) = app.write_evidence(notes);
    let _ = id;
    println!("  [{}] {} {:.1}s", if ok { "ok" } else { "FAIL" }, id, began.elapsed().as_secs_f32());
    app.finish();
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
