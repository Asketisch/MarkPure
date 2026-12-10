//! 光标邻近语法揭示，作为 AST 解析 seam 的一种模式。
//!
//! 这里只观察**同一次** pulldown-cmark 事件流（同一套 `md_options`）
//! 里的行内区间，并复用同一个 [`InlineBuilder`] 生成带 marker /
//! preedit 样式的 run 与 SourceMap。reveal 模块只是一个薄 adapter。

use super::inline::InlineBuilder;
use super::{InlineContent, InlineExtra, InlineRun, InlineStyle};
use crate::sourcemap::SourceMap;
use pulldown_cmark::{Event, Tag};
use std::ops::Range;

/// 光标接触阈值（字节数）。
const NEAR_THRESHOLD: usize = 2;

/// 一次解析期间累积的光标上下文。区间为相对整个 source 的绝对偏移。
pub(super) struct CaretContext<'a> {
    caret: usize,
    ime_preedit: Option<&'a str>,
    elements: Vec<Range<usize>>,
}

impl<'a> CaretContext<'a> {
    pub(super) fn new(caret: usize, ime_preedit: Option<&'a str>) -> Self {
        Self { caret, ime_preedit, elements: Vec::new() }
    }

    /// 观察一个已经解析好的事件——不启动第二套语法选项。
    pub(super) fn observe(&mut self, ev: &Event<'_>, range: &Range<usize>) {
        if matches!(
            ev,
            Event::Start(
                Tag::Strong
                    | Tag::Emphasis
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
                    | Tag::Superscript
                    | Tag::Subscript
            ) | Event::Code(_)
                | Event::InlineMath(_)
                | Event::FootnoteReference(_)
        ) {
            self.elements.push(range.clone());
        }
    }

    fn caret_rel(&self, base: usize) -> usize {
        self.caret.saturating_sub(base)
    }

    /// 是否需要把语法标记展开到展示文本里。
    pub(super) fn should_reveal(&self, block_src: &str, base: usize, is_heading: bool) -> bool {
        let caret = self.caret_rel(base);
        let elements = self.local_elements(base, block_src);
        let near_any = elements
            .iter()
            .any(|r| caret + NEAR_THRESHOLD >= r.start && caret <= r.end + NEAR_THRESHOLD);
        let near_heading_prefix = is_heading
            && block_src
                .find(' ')
                .is_some_and(|sp| caret <= sp + NEAR_THRESHOLD);
        near_any
            || near_heading_prefix
            || self.ime_preedit.is_some_and(|p| !p.is_empty())
    }

    /// 把块内区间重基为块内偏移，并补上 pulldown 不产事件的 `==hl==`。
    fn local_elements(&self, base: usize, block_src: &str) -> Vec<Range<usize>> {
        let len = block_src.len();
        let mut out: Vec<Range<usize>> = self
            .elements
            .iter()
            .filter_map(|r| {
                let start = r.start.checked_sub(base)?;
                let end = r.end.checked_sub(base)?;
                (start <= len && end <= len && start <= end).then_some(start..end)
            })
            .collect();
        out.extend(highlight_ranges(block_src));
        out
    }

    /// 重置构建器内容并按标记掩码重新发射块内原文。所有 run 都经
    /// 同一个 builder 生成，SourceMap 与样式机制不再有第二份实现。
    pub(super) fn reveal_builder(
        &self,
        builder: &mut InlineBuilder,
        block_src: &str,
        base: usize,
    ) {
        let caret = self.caret_rel(base).min(block_src.len());
        let elements = self.local_elements(base, block_src);

        builder.clear_content();

        let mut marker_mask = vec![false; block_src.len()];
        let hash_prefix = block_src.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hash_prefix)
            && block_src.as_bytes().get(hash_prefix) == Some(&b' ')
        {
            for b in &mut marker_mask[..=hash_prefix] {
                *b = true;
            }
        }

        for r in elements {
            let active = caret + NEAR_THRESHOLD >= r.start && caret <= r.end + NEAR_THRESHOLD;
            if !active {
                continue;
            }
            let slice = block_src.get(r.clone()).unwrap_or("");
            if slice.starts_with("**") && slice.ends_with("**") && slice.len() >= 4 {
                marker_mask[r.start..r.start + 2].fill(true);
                marker_mask[r.end - 2..r.end].fill(true);
            } else if (slice.starts_with('*')
                || slice.starts_with('_')
                || slice.starts_with('`')
                || slice.starts_with('$'))
                && slice.len() >= 2
            {
                marker_mask[r.start] = true;
                marker_mask[r.end - 1] = true;
            } else if (slice.starts_with("~~") && slice.ends_with("~~")
                || slice.starts_with("==") && slice.ends_with("=="))
                && slice.len() >= 4
            {
                marker_mask[r.start..r.start + 2].fill(true);
                marker_mask[r.end - 2..r.end].fill(true);
            }
        }

        let mut i = 0usize;
        while i < block_src.len() {
            if i == caret {
                if let Some(pre) = self.ime_preedit.filter(|p| !p.is_empty()) {
                    builder.push_generated(
                        pre,
                        base + caret,
                        InlineStyle { preedit: true, ..Default::default() },
                        InlineExtra::None,
                    );
                }
            }
            let is_m = marker_mask[i];
            let mut j = i + 1;
            while j < block_src.len()
                && j != caret
                && marker_mask[j] == is_m
                && block_src.is_char_boundary(j)
            {
                j += 1;
            }
            while j < block_src.len() && !block_src.is_char_boundary(j) {
                j += 1;
            }
            builder.push_revealed_segment(&block_src[i..j], base + i, is_m, false);
            i = j;
        }
        if caret == block_src.len() {
            if let Some(pre) = self.ime_preedit.filter(|p| !p.is_empty()) {
                builder.push_generated(
                    pre,
                    base + caret,
                    InlineStyle { preedit: true, ..Default::default() },
                    InlineExtra::None,
                );
            }
        }
    }
}

/// 顶层段落 / 标题的统一展开钩子：只在光标确实邻近语法时重建 run。
pub(super) fn maybe_reveal(
    ctx: Option<&CaretContext<'_>>,
    builder: &mut InlineBuilder,
    src: &str,
    range: &Range<usize>,
    is_heading: bool,
) {
    if let Some(ctx) = ctx {
        let block_src = src.get(range.clone()).unwrap_or("");
        if ctx.should_reveal(block_src, range.start, is_heading) {
            ctx.reveal_builder(builder, block_src, range.start);
        }
    }
}

/// pulldown-cmark 没有 highlight 事件：`==x==` 留在 Text 里，
/// 用一次纯字符串扫描补齐区间（不是第二次解析）。
fn highlight_ranges(src: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut cur = 0usize;
    while let Some(rel) = src[cur..].find("==") {
        let s = cur + rel;
        if let Some(rel_end) = src.get(s + 2..).and_then(|tail| tail.find("==")) {
            if rel_end > 0 {
                let e = s + 2 + rel_end + 2;
                out.push(s..e);
                cur = e;
                continue;
            }
        }
        break;
    }
    out
}

/// 非段落 / 标题叶子块的回退：逐字展示原文并在光标处插入预编辑。
pub fn verbatim_inline(
    src: &str,
    caret: Option<usize>,
    preedit: Option<&str>,
) -> InlineContent {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut map = SourceMap::default();
    let at = caret.unwrap_or(src.len()).min(src.len());
    let (left, right) = src.split_at(at);
    if !left.is_empty() {
        text.push_str(left);
        map.push(0, 0, left.len());
        runs.push(InlineRun {
            byte_range: 0..left.len(),
            style: InlineStyle::default(),
            extra: InlineExtra::None,
        });
    }
    if let Some(pre) = preedit.filter(|p| !p.is_empty()) {
        let t0 = text.len();
        text.push_str(pre);
        let t1 = text.len();
        map.push(t0, at, 0);
        runs.push(InlineRun {
            byte_range: t0..t1,
            style: InlineStyle { preedit: true, ..Default::default() },
            extra: InlineExtra::None,
        });
    }
    if !right.is_empty() {
        let t0 = text.len();
        text.push_str(right);
        let t1 = text.len();
        map.push(t0, at, right.len());
        runs.push(InlineRun {
            byte_range: t0..t1,
            style: InlineStyle::default(),
            extra: InlineExtra::None,
        });
    }
    InlineContent {
        text,
        runs,
        images: Vec::new(),
        map,
        source_base: 0,
    }
}
