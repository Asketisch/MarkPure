//! 所见即所得视图的逐帧排版入口：行号栏宽度、活动标签页的重排、视口跟随光标。

use crate::i18n_helpers::{default_ui_font, typeset_labels};
use crate::state::MarkPureWindow;
use crate::wysiwyg_canvas::pf;
use crate::wysiwyg_gutter::GUTTER_WIDTH;
use crate::wysiwyg_measurer::GpuiMeasurer;
use gpui_kit::Window;
use mp_editor::{TabSession, ViewMode};
use mp_typeset::{LaidDocument, TypesetOptions, layout_document};

impl MarkPureWindow {
    /// 编辑视图（所见即所得 / 分屏右半）的行号栏宽度；预览与关闭行号时为 0。
    pub fn gutter_width(&self) -> f32 {
        if self.config.editor.line_numbers && self.view_mode() != ViewMode::Preview {
            GUTTER_WIDTH
        } else {
            0.0
        }
    }

    pub fn relayout_active_tab(&mut self, viewport_w: f32, window: &Window) {
        let view_h = self.last_canvas_bounds.map(|b| pf(b.size.height)).unwrap_or(800.0);
        let gutter_width = self.gutter_width();
        // 编辑视图里段内软换行各占一行，回车才看得到换行、行号才逐行对应；
        // 预览保持 CommonMark 的折叠。
        let line_soft_breaks = self.view_mode() != ViewMode::Preview;
        let Some(tab) = self.manager.active_tab_mut() else {
            self.laid_doc = LaidDocument::default();
            return;
        };
        let scroll_y = tab.scroll_y;
        let ov = tab.live_override_for_caret();
        tab.ensure_parsed();
        let ui_fam = default_ui_font().to_string();
        let mono_fam = self.config.editor.font_family.clone();
        let mut measurer = GpuiMeasurer {
            window,
            ui_family: ui_fam,
            mono_family: mono_fam,
        };
        let labels = typeset_labels(&self.translations);
        let opts = TypesetOptions {
            viewport_width: viewport_w.max(360.0),
            base_size: (self.config.editor.font_size as f32).clamp(11.0, 32.0),
            text_width: self.config.editor.text_width,
            theme: &self.cached_resolved_theme,
            theme_hash: self.cached_theme_hash,
            live_override: ov,
            folded_headings: &tab.folded_headings,
            labels,
            gutter_width,
            line_soft_breaks,
            // 只给视口附近的块带图元：长文档每帧不必深拷贝全部缓存块。
            visible_y: scroll_y..scroll_y + view_h,
        };
        self.laid_doc = layout_document(&tab.parsed, &opts, &mut self.layout_cache, &mut measurer);
        if let Some(tab) = self.manager.active_tab_mut() {
            follow_caret(&mut self.caret_seen, self.typewriter_mode, &self.laid_doc, tab, view_h);
        }
    }
}

/// 光标挪过位置时让它留在视口里。
///
/// 回归：旧实现只在打字机模式下每帧把光标行钉在固定高度（滚轮滚走的页面一松手
/// 就被拽回去），其余模式下按方向键、回车把光标带出视口后，光标就一直留在
/// 屏幕外。
///
/// 只在 `(活动标签页, 光标字节)` 变化时滚动：滚轮与滚动条不动光标，所以用户
/// 滚到别处阅读时不会被拽回。
fn follow_caret(
    caret_seen: &mut Option<(String, usize)>,
    typewriter: bool,
    laid: &LaidDocument,
    tab: &mut TabSession,
    view_h: f32,
) {
    let Some(caret) = tab.selection.primary_position() else { return };
    let caret_byte = tab.document.char_to_byte(caret);
    let seen = Some((tab.id.clone(), caret_byte));
    let moved = *caret_seen != seen;
    *caret_seen = seen;
    if !moved {
        return;
    }
    let Some((_, y, h)) = laid.byte_to_point(caret_byte) else { return };
    let max_scroll = (laid.total_height - view_h).max(0.0);
    // 打字机：光标行固定在视口上方约 260px。其余模式：只在光标出界时做最小
    // 滚动，上下各留几行的余量。
    let target = if typewriter {
        y - TYPEWRITER_LINE
    } else if y < tab.scroll_y + CARET_MARGIN {
        y - CARET_MARGIN
    } else if y + h > tab.scroll_y + view_h - CARET_MARGIN {
        y + h - (view_h - CARET_MARGIN)
    } else {
        return;
    };
    tab.scroll_y = target.clamp(0.0, max_scroll);
}

/// 打字机模式下光标行距视口顶部的距离。
const TYPEWRITER_LINE: f32 = 260.0;
/// 光标出界时视口多滚出的余量。
const CARET_MARGIN: f32 = 56.0;
