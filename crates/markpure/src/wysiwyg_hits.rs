//! WYSIWYG 画布命中区处理：复选框、标题折叠、图片、表格、Mermaid 缩放、
//! 复制代码、Wiki/外链、标签与脚注跳转。

use crate::state::MarkPureWindow;
use mp_typeset::HitKind;
use std::path::Path;

/// 命中一种交互元素：`true` 表示已消费（不再落到光标定位）。
pub fn handle_hit_action(
    win: &mut MarkPureWindow,
    kind: HitKind,
    w: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<MarkPureWindow>,
) -> bool {
    match kind {
        HitKind::Checkbox { source_byte, .. } => {
            if let Some(t) = win.manager.active_tab_mut() {
                t.toggle_checkbox_at(source_byte, crate::state::now_ms());
            }
            true
        }
        HitKind::HeadingFold(bi) => {
            if let Some(t) = win.manager.active_tab_mut() {
                if !t.folded_headings.remove(&bi) {
                    t.folded_headings.insert(bi);
                }
                win.layout_cache.clear();
            }
            true
        }
        HitKind::Image(range) => {
            win.active_image_hit = Some(range);
            true
        }
        HitKind::TableCell { block_index, row, col } => {
            if let Some(tab) = win.manager.active_tab()
                && let Some(range) = tab.parsed.ranges.get(block_index).cloned()
            {
                win.active_table_hit = Some((range, row, col));
            }
            true
        }
        HitKind::DiagramZoom(src) => {
            win.diagram_zoom_scale = 1.0;
            win.active_modal = Some(crate::state::ModalKind::DiagramZoom(src));
            true
        }
        HitKind::CodeCopy(code) => {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(code));
            win.status_message = Some(win.tr("status.copied_code", "Copied code block").to_string());
            true
        }
        HitKind::WikiLink(target) => {
            let cands = mp_editor::wikilink_candidates(&win.hub.all_files, &target);
            if let Some((_, p)) = cands.first() {
                crate::commands_exec::open_path_in_manager(win, Path::new(p), w, cx);
            }
            true
        }
        HitKind::Link(url) => {
            if let Some(rest) = url.strip_prefix("#block:") {
                if let Ok(bi) = rest.parse::<usize>()
                    && let (Some(&y), Some(tab)) = (win.laid_doc.tops.get(bi), win.manager.active_tab_mut())
                {
                    tab.scroll_y = (y - 16.0).max(0.0);
                }
            } else if url.starts_with("http") {
                cx.open_url(&url);
            }
            true
        }
        HitKind::Tag(_) => {
            win.inspector_tab = Some(crate::state::InspectorTab::Tags);
            true
        }
        HitKind::FootnoteRef { label, number, .. } => {
            scroll_to_footnote(win, &label, number);
            true
        }
    }
}

/// 滚动到匹配 label/序号的脚注定义块。
fn scroll_to_footnote(win: &mut MarkPureWindow, label: &str, number: usize) {
    let _ = win.manager.active_tab().iter().find_map(|t| t.parsed.blocks.iter().position(|b| {
        matches!(b, markdown::ast::MdBlock::FootnoteDef { label: l, number: n, .. }
            if *l == label || *n == number)
    })).and_then(|bi| {
        let y = win.laid_doc.tops.get(bi).copied()?;
        let tab = win.manager.active_tab_mut()?;
        tab.scroll_y = (y - 16.0).max(0.0);
        Some(())
    });
}
