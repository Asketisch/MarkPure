//! `E2eApp`：无头 GPUI 上下文里的真实 `MarkPureWindow`，加上场景工作区与证据目录。
//!
//! 启动流程与 `main.rs` 一致（同一套 `gpui_kit::init` / 语言 / 用户快捷键绑定），
//! 只是不接原生菜单栏，窗口也不上屏。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext, Window, px, size,
    platform::{current_headless_renderer, current_platform},
    test::TestWindowExt as _,
};
use markpure::state::MarkPureWindow;
use mt_core::config::AppConfig;
use mt_core::i18n::resolve_locale;
use mt_core::keymap::load_keybindings;

use super::evidence::{Frame, StepRecord, Trace, write_frames, write_report, write_trace};
use super::ui::UiSnapshot;

/// 应用启动前就能读到的目录：用来预置配置文件与工作区文件。
#[derive(Clone, Debug)]
pub struct E2eDirs {
    /// 场景工作区：场景读写的文件都放这里。
    pub root: PathBuf,
    /// 等于环境变量 `MARKPURE_CONFIG_DIR`。
    pub config_dir: PathBuf,
    /// 证据目录。
    pub artifacts: PathBuf,
}

/// 场景启动应用之前的准备动作。
pub enum Setup {
    /// 从基线配置出发按需修改（基线：英文界面、关闭拼写检查），写成 `config.toml`。
    Config(fn(&mut AppConfig, &E2eDirs)),
    /// 完全自己准备配置目录，例如预置一份损坏的配置。
    Raw(fn(&E2eDirs)),
}

/// 基线配置：把随机器而变的设置钉死，断言才稳定。
#[allow(clippy::field_reassign_with_default)]
fn baseline_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.language = Some("en".to_string());
    cfg.editor.spellcheck_enabled = false;
    cfg
}

pub struct E2eApp {
    pub id: String,
    pub entity: Entity<MarkPureWindow>,
    pub cx: HeadlessAppContext,
    pub window: AnyWindowHandle,
    pub root: PathBuf,
    pub config_dir: PathBuf,
    pub artifacts: PathBuf,
    /// 是否出截图：有离屏渲染器，且未用 `MP_E2E_NO_SHOTS=1` 关闭。
    pub shots: bool,
    pub trace: Trace,
}

impl E2eApp {
    /// 必须由运行器以 `--child` 启动：父进程负责注入独立的 `MARKPURE_CONFIG_DIR`。
    pub fn boot(id: &str) -> Self {
        Self::boot_with(id, Setup::Config(|_, _| {}))
    }

    /// `setup` 在应用启动之前运行，可改配置、往工作区预置文件。
    pub fn boot_with(id: &str, setup: Setup) -> Self {
        let dirs = prepare_dirs(id);
        match setup {
            Setup::Config(configure) => {
                let mut cfg = baseline_config();
                configure(&mut cfg, &dirs);
                let text = toml::to_string_pretty(&cfg).expect("serialize baseline config");
                std::fs::write(dirs.config_dir.join("config.toml"), text).expect("write config.toml");
            }
            Setup::Raw(raw) => raw(&dirs),
        }

        let renderer_error: Arc<Mutex<Option<String>>> = Arc::default();
        let note = renderer_error.clone();
        let mut cx = HeadlessAppContext::with_platform(
            current_platform(true).text_system(),
            Arc::new(gpui_kit::assets::AllAssets),
            move || match current_headless_renderer() {
                Ok(renderer) => Ok(renderer),
                Err(e) => {
                    *note.lock().unwrap() = Some(e.to_string());
                    Ok(None)
                }
            },
        );

        // 与 main.rs 相同的启动序列（除原生菜单）。
        let startup_cfg = AppConfig::load(&AppConfig::config_path());
        let startup_locale = resolve_locale(startup_cfg.language.as_deref());
        let bindings = load_keybindings();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::set_locale(startup_locale);
            markpure::actions::bind_user_keymap(&bindings, cx);
        });

        let mut slot: Option<Entity<MarkPureWindow>> = None;
        let handle = cx
            .open_window(size(px(1240.0), px(820.0)), |window, cx| {
                let win = cx.new(|cx| {
                    let win = MarkPureWindow::new(None, window, cx);
                    win.start_background_loop(window, cx);
                    win
                });
                slot = Some(win.clone());
                win
            })
            .expect("open headless window");
        cx.run_until_parked();

        if let Some(err) = renderer_error.lock().unwrap().clone() {
            eprintln!("mp_e2e: 本平台没有离屏渲染器，跳过截图（{err}）");
        }
        let shots = renderer_error.lock().unwrap().is_none() && std::env::var_os("MP_E2E_NO_SHOTS").is_none();

        let mut app = Self {
            id: id.to_string(),
            entity: slot.expect("root entity is captured when the window opens"),
            cx,
            window: handle.into(),
            root: dirs.root,
            config_dir: dirs.config_dir,
            artifacts: dirs.artifacts,
            shots,
            trace: Trace::default(),
        };
        app.pump();
        app
    }

    /// 记录一步：执行动作，量耗时，抓 UI 快照与（可用时的）一帧像素。
    /// 步骤内的断言失败会展开到这里，由运行器归因到当前步。
    pub fn step(&mut self, name: impl Into<String>, action: impl FnOnce(&mut Self)) -> &mut Self {
        let name = name.into();
        let started = Instant::now();
        self.trace.current = Some((self.trace.steps.len() + 1, name.clone()));
        action(self);
        let ms = started.elapsed().as_millis() as u64;
        let ui = self.ui();
        let frame = self.capture();
        self.trace.current = None;
        self.trace.steps.push(StepRecord { name, ms, ui, frame });
        self
    }

    /// 在轨迹里留一条说明性标记（不执行任何动作）。
    pub fn note(&mut self, what: impl Into<String>) -> &mut Self {
        let what = what.into();
        self.step(format!("note {what}"), |_| {})
    }

    /// 渲染一帧并跑完已就绪的任务。
    pub fn pump(&mut self) {
        self.with_raw(|window, cx| window.render_frame(cx));
        self.cx.run_until_parked();
    }

    /// 当前界面的语义快照。
    pub fn ui(&mut self) -> UiSnapshot {
        self.read(UiSnapshot::capture)
    }

    /// 抓当前帧；失败时返回 None（证据缺失不应掩盖真正的失败原因）。
    pub fn capture(&mut self) -> Option<Frame> {
        if !self.shots {
            return None;
        }
        let img = self.cx.capture_screenshot(self.window).ok()?;
        let (width, height) = (img.width(), img.height());
        Some(Frame { width, height, raw: img.into_raw() })
    }

    /// 以窗口实体身份执行：`win` 是真实的 `MarkPureWindow`。
    pub fn with_win<R>(
        &mut self,
        f: impl FnOnce(&mut MarkPureWindow, &mut Window, &mut App) -> R,
    ) -> R {
        let entity = self.entity.clone();
        self.cx
            .update_window(self.window, |_, window, cx| entity.update(cx, |win, cx| f(win, window, cx)))
            .expect("e2e window is open")
    }

    /// 在窗口实体上执行，拿到真实的 `Context<MarkPureWindow>`（`cx.notify()` 等可用）。
    pub fn update_entity<R>(
        &mut self,
        f: impl FnOnce(&mut MarkPureWindow, &mut Window, &mut Context<MarkPureWindow>) -> R,
    ) -> R {
        let entity = self.entity.clone();
        self.cx
            .update_window(self.window, |_, window, cx| {
                entity.update(cx, |win, cx| f(win, window, cx))
            })
            .expect("e2e window is open")
    }

    /// 直接操作窗口（分发事件、查询元素）。
    pub fn with_raw<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| f(window, cx))
            .expect("e2e window is open")
    }

    /// 只读地查看应用状态。
    pub fn read<R>(&mut self, f: impl FnOnce(&MarkPureWindow, &Window) -> R) -> R {
        let entity = self.entity.clone();
        self.with_raw(|window, cx| {
            let win = entity.read(cx);
            f(win, window)
        })
    }

    /// 工作区内的绝对路径。
    pub fn abs(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.root.join(rel.as_ref())
    }

    /// 场景结束后写出全部证据。返回 (是否通过, `report.md` 路径)。
    pub fn write_evidence(&mut self, notes: Vec<String>) -> (bool, PathBuf) {
        let ok = self.trace.failure.is_none();
        let dir = &self.artifacts;
        if let Err(e) = write_trace(dir, &self.id, &self.trace) {
            eprintln!("mp_e2e: cannot write trace: {e}");
        }
        let frames = write_frames(dir, &self.trace, !ok);
        let report = write_report(dir, &self.id, &self.trace, &frames, &notes).unwrap_or_else(|e| {
            eprintln!("mp_e2e: cannot write report: {e}");
            dir.join("report.md")
        });
        (ok, report)
    }

    /// 关闭窗口并释放实体；实体泄漏会在这里 panic，场景随之判失败。
    pub fn finish(self) {
        let Self { entity, mut cx, .. } = self;
        drop(entity);
        cx.update(|cx| cx.shutdown());
    }
}

/// 每次运行都重建证据目录；工作区与配置目录保留在证据目录里，便于事后查看。
fn prepare_dirs(id: &str) -> E2eDirs {
    let base = std::env::var_os("MP_E2E_ARTIFACTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target").join("e2e"));
    let artifacts = base.join(id);
    let dirs = E2eDirs {
        root: artifacts.join("workspace"),
        config_dir: artifacts.join("config"),
        artifacts: artifacts.clone(),
    };
    let injected = std::env::var_os("MARKPURE_CONFIG_DIR").map(PathBuf::from);
    assert_eq!(
        injected.as_deref(),
        Some(dirs.config_dir.as_path()),
        "mp_e2e 的场景进程必须由运行器启动：MARKPURE_CONFIG_DIR 应为 {}",
        dirs.config_dir.display()
    );
    let _ = std::fs::remove_dir_all(&dirs.artifacts);
    std::fs::create_dir_all(&dirs.root).expect("create workspace dir");
    std::fs::create_dir_all(&dirs.config_dir).expect("create config dir");
    dirs
}
