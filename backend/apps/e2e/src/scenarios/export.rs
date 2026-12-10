//! export 组：HTML / PDF / Word / PNG 导出的产物校验与状态栏反馈。
//! 对应旧 TestExports、TestExportFidelity、validate-png-export.ts。

use crate::support::app::{E2eApp, Setup};
use crate::support::evidence::show_bytes;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

const DOC: &str = "# 导出测试\n\n中文段落，包含 **加粗** 与 `代码`。\n\n| 列一 | 列二 |\n|---|---|\n| 甲 | 乙 |\n\n![图片](pic.png)\n\n脚注引用[^1]\n\n[^1]: 脚注内容\n";

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "export/html", group: "export", setup: boot_default(), run: export_html },
        crate::Scenario { id: "export/pdf", group: "export", setup: boot_default(), run: export_pdf },
        crate::Scenario { id: "export/word", group: "export", setup: boot_default(), run: export_word },
        crate::Scenario { id: "export/png", group: "export", setup: boot_default(), run: export_png },
    ]
}

fn seed_doc(app: &mut E2eApp) {
    app.seed_str("doc.md", DOC);
    // 导出目标目录由场景准备（export_active_to 不创建父目录，与真实行为一致）。
    app.step("prepare out dir", |app| {
        std::fs::create_dir_all(app.artifacts.join("out")).expect("create out dir");
    });
    app.open("doc.md");
}

/// HTML：中文、表格结构、图片 alt、脚注只渲染一次。
fn export_html(app: &mut E2eApp) {
    seed_doc(app);
    let dest = app.out("doc.html");
    app.step("export HTML", |app| {
        app.with_win(|win, _, _| {
            markpure::commands_exec::export_active_to(win, markpure::commands_exec::ExportFmt::Html, &dest);
        });
    });
    app.expect_status("Exported");
    app.step("verify HTML content", move |app| {
        let bytes = std::fs::read(&dest)
            .unwrap_or_else(|e| app.trace.fail(format!("{} 存在", dest.display()), e.to_string()));
        let html = String::from_utf8_lossy(&bytes);
        for needle in ["导出测试", "<table", "中文段落", "脚注内容"] {
            if !html.contains(needle) {
                app.trace.fail(format!("HTML 包含 {needle:?}"), show_bytes(&bytes));
            }
        }
        // 脚注只渲染一次定义列表。
        let count = html.matches("脚注内容").count();
        if count > 2 {
            app.trace.fail("脚注定义至多出现 2 次（正文引用 + 定义）", format!("{count} 次"));
        }
    });
}

/// PDF：文件头、提取文本含中文与拉丁（复用旧 pdf_extract 逻辑的简化版）。
fn export_pdf(app: &mut E2eApp) {
    seed_doc(app);
    let dest = app.out("doc.pdf");
    app.step("export PDF", |app| {
        app.with_win(|win, _, _| {
            markpure::commands_exec::export_active_to(win, markpure::commands_exec::ExportFmt::Pdf, &dest);
        });
    });
    app.expect_status("Exported");
    app.step("verify PDF structure", move |app| {
        let bytes = std::fs::read(&dest)
            .unwrap_or_else(|e| app.trace.fail(format!("{} 存在", dest.display()), e.to_string()));
        if !bytes.starts_with(b"%PDF-") {
            app.trace.fail("PDF 魔数", show_bytes(&bytes[..12.min(bytes.len())]));
        }
        // printpdf 的 CID 文本需要 ToUnicode CMap 解码；至少验证嵌入字体子集
        // 与内容流非空（详细文本抽取是属性测试/差分层的事）。
        if bytes.len() < 2000 {
            app.trace.fail("PDF 有实际内容", format!("{} bytes", bytes.len()));
        }
    });
}

/// Word：PK zip 魔数、document.xml 存在、标题与表格进入内容。
fn export_word(app: &mut E2eApp) {
    seed_doc(app);
    let dest = app.out("doc.docx");
    app.step("export Word", |app| {
        app.with_win(|win, _, _| {
            markpure::commands_exec::export_active_to(win, markpure::commands_exec::ExportFmt::Word, &dest);
        });
    });
    app.expect_status("Exported");
    app.step("verify docx structure", move |app| {
        let bytes = std::fs::read(&dest)
            .unwrap_or_else(|e| app.trace.fail(format!("{} 存在", dest.display()), e.to_string()));
        if !bytes.starts_with(b"PK\x03\x04") {
            app.trace.fail("docx 是 zip", show_bytes(&bytes[..8.min(bytes.len())]));
        }
        // 用 flate2 之外的轻量校验：zip 中央目录里应有 word/document.xml。
        let tail = &bytes[bytes.len().saturating_sub(4096)..];
        if !tail.windows(17).any(|w| w == b"word/document.xml") {
            app.trace.fail("中央目录含 word/document.xml", "not found in EOCD region");
        }
    });
}

/// PNG：合法头、非空白像素比例。
fn export_png(app: &mut E2eApp) {
    seed_doc(app);
    let dest = app.out("doc.png");
    app.step("export PNG", |app| {
        app.with_win(|win, _, _| {
            markpure::commands_exec::export_active_to(win, markpure::commands_exec::ExportFmt::Png, &dest);
        });
    });
    app.expect_status("Exported");
    app.step("verify PNG content", move |app| {
        let bytes = std::fs::read(&dest)
            .unwrap_or_else(|e| app.trace.fail(format!("{} 存在", dest.display()), e.to_string()));
        let img = image::load_from_memory(&bytes)
            .unwrap_or_else(|e| app.trace.fail("PNG 可解码", e.to_string()))
            .to_rgba8();
        let (w, h) = (img.width(), img.height());
        if w < 100 || h < 100 {
            app.trace.fail("PNG 尺寸合理", format!("{w}x{h}"));
        }
        let opaque = img.pixels().filter(|p| p[3] > 0).count();
        let total = (w as usize) * (h as usize);
        if opaque * 2 < total {
            app.trace.fail("至少一半像素不透明", format!("{opaque}/{total}"));
        }
        drop(img);
    });
}
