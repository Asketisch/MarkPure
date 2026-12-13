//! Deep rendering module: the one place that decides how a diagram is
//! produced, and the one place that owns offline raster mechanics.
//!
//! `raster.rs` is the implementation behind this seam — it paints
//! `DisplayItem`s and encodes PNG bytes but makes no policy decision. Callers
//! (HTML, Word, PDF, PNG save) are adapters: they ask this module for a diagram
//! (SVG markup, PNG bytes, or the unavailable policy) and never inspect an
//! environment switch or pick a renderer themselves. Test injection lives
//! behind `#[cfg(test)]`, so neither the switch nor a mutex is part of the
//! interface seen by callers.

use crate::raster::{render_item_groups_to_png, CosmicMeasurer};
use markdown::ast::parse_document;
use mp_typeset::{
    layout_document, layout_mermaid, LayoutCache, TypesetLabels, TypesetOptions,
};
use mt_core::config::TextWidth;
use mt_core::theme::{builtin_theme, ThemeId};
use std::collections::HashSet;

/// The single "diagram unavailable" policy. Every format renders this same
/// sentence when neither `mmdc` nor the pure-Rust renderer can help.
pub(crate) fn diagram_unavailable_message() -> &'static str {
    "[Mermaid diagram unavailable: mmdc not installed or render failed]"
}

/// Is the pure-Rust fallback available? The environment no longer decides
/// this at each call site; in tests a single injected backend decides it.
fn pure_rust_enabled() -> bool {
    !forced_unavailable()
}

/// Pure-Rust Markdown → PNG bytes (`tiny-skia` + `cosmic-text` offscreen).
pub fn render_markdown_to_png_bytes(
    markdown: &str,
    theme_id: Option<ThemeId>,
) -> Result<Vec<u8>, String> {
    let tid = theme_id.unwrap_or(ThemeId::Light);
    let theme = builtin_theme(tid).colors.resolve(tid.is_dark());
    let doc = parse_document(markdown, false);
    let folded = HashSet::new();
    let mut cache = LayoutCache::default();
    let mut measurer = CosmicMeasurer::new();
    let viewport_width = 920.0;
    let opts = TypesetOptions {
        viewport_width,
        base_size: 16.0,
        text_width: TextWidth::Standard,
        theme: &theme,
        theme_hash: 1,
        live_override: None,
        folded_headings: &folded,
        labels: TypesetLabels::default(),
        // 导出是阅读产物：不设行号栏，软换行按 CommonMark 折成空格（不画编辑记号）。
        gutter_width: 0.0,
        line_soft_breaks: false,
        visible_y: 0.0..f32::MAX,
    };
    let laid = layout_document(&doc, &opts, &mut cache, &mut measurer);
    let groups: Vec<(&[mp_typeset::DisplayItem], f32, f32)> = laid
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.items.as_slice(), laid.content_left, laid.tops[i]))
        .collect();
    let total_h = laid.total_height.clamp(240.0, 8192.0);
    let scale = if total_h > 4000.0 { 1.0 } else { 2.0 };
    render_item_groups_to_png(viewport_width, total_h, scale, theme.bg, &groups, &mut measurer)
}

/// Pure-Rust Mermaid → PNG bytes (no `mmdc`).
pub fn render_mermaid_diagram_to_png(source: &str) -> Result<Vec<u8>, String> {
    let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
    let mut measurer = CosmicMeasurer::new();
    let diag = layout_mermaid(source, 760.0, 15.0, &theme, &mut measurer);
    if !diag.supported {
        return Err("unsupported mermaid syntax for pure-Rust renderer".into());
    }
    let groups = [(diag.items.as_slice(), 0.0, 0.0)];
    render_item_groups_to_png(
        diag.width.max(120.0),
        diag.height.max(80.0),
        2.0,
        theme.bg,
        &groups,
        &mut measurer,
    )
}

/// Shared Mermaid PNG entry for Word and PDF: try `mmdc` cache first, fall
/// back to pure-Rust rasterisation, and reduce every failure to the one
/// unavailability policy. A single decision point replaces the previous
/// per-format checks of `MMDC_DISABLED`.
pub(crate) fn render_mermaid_for_export(source: &str) -> Result<Vec<u8>, String> {
    if forced_unavailable() {
        return Err(diagram_unavailable_message().to_string());
    }
    if forced_pure_rust() {
        return render_mermaid_diagram_to_png(source)
            .map_err(|_| diagram_unavailable_message().to_string());
    }
    markdown::render_mermaid_to_png_cached(source)
        .or_else(|_| render_mermaid_diagram_to_png(source))
        .map_err(|_| diagram_unavailable_message().to_string())
}

/// Pure-Rust Mermaid → inline SVG for the HTML adapter's fallback upgrade.
/// `None` means "keep the source fallback markup" — the same policy as a
/// failed PNG render, expressed once.
pub(crate) fn mermaid_svg(source: &str) -> Option<String> {
    if !pure_rust_enabled() || !markdown::validate_mermaid(source) {
        return None;
    }
    let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
    let mut measurer = mp_typeset::ApproxMeasurer;
    let diag = layout_mermaid(source, 720.0, 14.0, &theme, &mut measurer);
    if diag.supported {
        Some(mp_typeset::diagram_to_svg(&diag, Some(theme.bg)))
    } else {
        None
    }
}

// ---- Test injection -------------------------------------------------------
// The production interface has no switch and no mutex. Under test a single
// injected backend replaces every former `MMDC_DISABLED` read; the guard
// serialises the tests that mutate it and restores Auto on drop.

#[cfg(test)]
mod decision {
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Mutex, MutexGuard};

    /// Auto = mmdc then fallback, PureRust = skip mmdc, Unavailable = policy.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Backend {
        /// 保留：mmdc 可用时优先，缺失回退纯 Rust。当前测试/策略固定走 PureRust。
        #[allow(dead_code)]
        Auto,
        PureRust,
        Unavailable,
    }

    static MODE: AtomicU8 = AtomicU8::new(0);
    static LOCK: Mutex<()> = Mutex::new(());

    fn code(b: Backend) -> u8 {
        match b {
            Backend::Auto => 0,
            Backend::PureRust => 1,
            Backend::Unavailable => 2,
        }
    }

    pub(crate) fn current() -> u8 {
        MODE.load(Ordering::Relaxed)
    }

    pub(crate) struct Guard {
        _lock: MutexGuard<'static, ()>,
    }

    pub(crate) fn backend_guard(backend: Backend) -> Guard {
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        MODE.store(code(backend), Ordering::Relaxed);
        Guard { _lock: lock }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            MODE.store(0, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
pub(crate) use decision::{backend_guard, Backend};

#[cfg(test)]
fn forced_pure_rust() -> bool {
    decision::current() == 1
}

#[cfg(test)]
fn forced_unavailable() -> bool {
    decision::current() == 2
}

#[cfg(not(test))]
fn forced_pure_rust() -> bool {
    false
}

#[cfg(not(test))]
fn forced_unavailable() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_bytes_flow_through_the_seam() {
        let md = "# MarkPure\n\nPure-Rust GPU & offscreen rendering with $E = mc^2$.\n\n```rust\nfn main() {}\n```\n";
        let bytes = render_markdown_to_png_bytes(md, Some(ThemeId::Light))
            .expect("pure-Rust PNG render");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = image::load_from_memory(&bytes).expect("decode rendered PNG");
        assert!(decoded.width() >= 900);
        assert!(decoded.height() >= 200);
    }

    #[test]
    fn mermaid_bytes_flow_through_the_seam() {
        let bytes = render_mermaid_diagram_to_png("flowchart LR\nA[Input] --> B[Output]")
            .expect("pure-Rust mermaid PNG");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = image::load_from_memory(&bytes).expect("decode mermaid PNG");
        assert!(decoded.width() > 100 && decoded.height() > 60);
    }

    #[test]
    fn backend_injection_selects_one_decision_point() {
        let src = "flowchart LR\nA[Input] --> B[Output]";
        let _guard = backend_guard(Backend::PureRust);
        let bytes = render_mermaid_for_export(src).expect("pure-Rust path");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(mermaid_svg(src).is_some());
    }

    #[test]
    fn unavailable_backend_uses_the_single_policy() {
        let _guard = backend_guard(Backend::Unavailable);
        let err = render_mermaid_for_export("flowchart LR\nA --> B").unwrap_err();
        assert_eq!(err, diagram_unavailable_message());
        assert!(mermaid_svg("flowchart LR\nA --> B").is_none());
    }
}
