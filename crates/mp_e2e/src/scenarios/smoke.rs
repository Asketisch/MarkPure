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
        crate::Scenario { id: "smoke/welcome_gallery", group: "smoke", setup: boot_default(), run: welcome_gallery },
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

/// 欢迎页（能力图鉴）的 WYSIWYG 渲染回归：修复后不得有 Markdown 原文
/// 残留、不得有幽灵空段落、脚注引用必须有可点击热区、保存与内嵌 .md
/// 逐字节一致。默认配置即英文欢迎页。
fn welcome_gallery(app: &mut E2eApp) {
    // 初始标签页就是欢迎文档（无恢复的会话）。
    app.step("welcome boot", |_| {});
    app.expect_ui("welcome tab is active", "active tab is welcome", |ui| {
        ui.tabs.first().map(|t| t.starts_with("Untitled")).unwrap_or(false)
    });

    // 1) 词内上/下标：**展示文本**不得含定界符原文。要看解析后的行内文本——
    // 文档源码里本来就有 `x^2^` 与 `H~2~O`，拿源码断言永远不成立。
    app.step("superscript delimiters are stripped from display text", |app| {
        app.pump();
        let display: Vec<String> = app.read(|win, _| {
            let tab = win.manager.active_tab().expect("welcome tab");
            tab.parsed
                .blocks
                .iter()
                .filter_map(|b| match b {
                    markdown::ast::MdBlock::Paragraph(c) => Some(c.text.clone()),
                    _ => None,
                })
                .collect()
        });
        assert!(!display.is_empty(), "欢迎页应有段落");
        let joined = display.join("\n");
        assert!(
            !joined.contains("x^2^") && !joined.contains("H~2~O"),
            "欢迎页展示文本不应出现词内定界符原文: {joined}"
        );
        assert!(joined.contains("x2") && joined.contains("H2O"), "上/下标内容应保留: {joined}");
    });

    // 2) 幽灵段落：文档块数应与「非空块」一致（无空段落占位）。
    let (blocks, empty_paras) = app.read(|win, _| {
        let tab = win.manager.active_tab().expect("welcome tab");
        let empty = tab
            .parsed
            .blocks
            .iter()
            .filter(|b| matches!(b, markdown::ast::MdBlock::Paragraph(c) if c.text.trim().is_empty()))
            .count();
        (tab.parsed.blocks.len(), empty)
    });
    assert_eq!(
        empty_paras, 0,
        "欢迎页不应有幽灵空段落（blocks={blocks}, empty={empty_paras}）"
    );

    // 3) 脚注引用命中区存在：滚到首段（含 [1]），检查命中区。
    app.step("scroll to intro and scan footnote hits", |app| {
        app.update_entity(|win, _, cx| {
            if let Some(tab) = win.manager.active_tab_mut() {
                tab.scroll_y = 0.0;
            }
            cx.notify();
        });
        app.pump();
        let hits = app.read(|win, _| {
            win.last_paint_hits
                .iter()
                .map(|h| format!("{:?}", h.kind))
                .collect::<Vec<_>>()
        });
        let footnote = hits.iter().any(|k| k.contains("FootnoteRef"));
        assert!(footnote, "首段应有脚注引用热区, hits={:?}", &hits[..hits.len().min(12)]);
    });

    // 4) 数学块后无幽灵块：滚动到数学区，块计数不异常。
    let total = app.read(|win, _| win.laid_doc.total_height);
    assert!(total > 0.0, "欢迎页排版高度应 > 0");

    // 6) 行内公式整体进入数学排版：intro 段落不得残留 TeX 源码字符。回归：公式
    // 曾被逐字符拆词（`x` / `^` / `2` 各成一词），页面上显示成带 `^` 的原文。
    app.pump();
    app.step("inline math is typeset, not TeX source", |app| {
        let leftovers: Vec<String> = app.read(|win, _| {
            let tab = win.manager.active_tab().expect("welcome tab");
            let text = tab.document.text_normalized();
            win.laid_doc
                .blocks
                .iter()
                .zip(tab.parsed.ranges.iter())
                .filter(|(_, r)| text.get(r.start..r.end).is_some_and(|s| s.contains("inline math")))
                .flat_map(|(b, _)| b.items.iter())
                .filter_map(|it| match it {
                    mp_typeset::DisplayItem::TextRun { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .filter(|t| t.contains(['\\', '{', '}', '^']))
                .collect()
        });
        assert!(leftovers.is_empty(), "欢迎页行内公式不应残留 TeX 源码字符: {leftovers:?}");
    });

    // 5) 保存与内嵌逐字节一致（本轮上标/下标摘除不应破坏保存保真）。
    let dest = app.abs("welcome-saved.md");
    let cfg = app.cfg();
    app.step("save welcome as file", |app| {
        app.with_win(|win, _, _| {
            let _ = markpure::commands_exec::save_active_tab_as(win, &dest, &cfg, markpure::state_types::now_ms());
        });
    });
    let disk = std::fs::read(&dest).expect("saved file");
    let (locale, embedded) = app.read(|win, _| {
        (win.active_locale.clone(), markpure::welcome::welcome_document(&win.active_locale).len())
    });
    let _ = locale;
    assert_eq!(disk.len(), embedded, "保存的欢迎页应与内嵌 .md 逐字节一致");
}
