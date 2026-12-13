//! 排版输出原语：渲染后端无关的绘制项、命中区域、光标锚点与测宽接口。

use mt_core::theme::RgbaColor;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LayoutRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }

    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontRole {
    Prose,
    ProseBold,
    ProseItalic,
    ProseBoldItalic,
    Mono,
    Math,
}

/// 由宿主渲染器（GPUI TextSystem 或离屏 cosmic-text）实现的文字度量回调。
pub trait TextMeasurer {
    fn measure_width(&mut self, text: &str, role: FontRole, size: f32) -> f32;
    fn line_height(&mut self, role: FontRole, size: f32) -> f32 {
        let _ = role;
        (size * 1.5).round().max(size + 4.0)
    }
}

/// 面向测试与单测的轻量等宽/比例估算器。
#[derive(Debug, Default, Clone, Copy)]
pub struct ApproxMeasurer;

impl TextMeasurer for ApproxMeasurer {
    fn measure_width(&mut self, text: &str, role: FontRole, size: f32) -> f32 {
        let unit = if role == FontRole::Mono {
            size * 0.6
        } else {
            size * 0.54
        };
        text.chars()
            .map(|c| if c > '\u{00ff}' { size * 0.98 } else { unit })
            .sum()
    }
}

/// 渲染无关的排版绘制命令。
#[derive(Debug, Clone, PartialEq)]
pub enum DisplayItem {
    FillRect {
        rect: LayoutRect,
        radius: f32,
        color: RgbaColor,
    },
    StrokeRect {
        rect: LayoutRect,
        radius: f32,
        width: f32,
        color: RgbaColor,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        width: f32,
        color: RgbaColor,
    },
    Polyline {
        points: Vec<(f32, f32)>,
        width: f32,
        color: RgbaColor,
        closed: bool,
        fill: Option<RgbaColor>,
    },
    ArcSector {
        cx: f32,
        cy: f32,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        fill: RgbaColor,
        stroke: Option<(f32, RgbaColor)>,
    },
    TextRun {
        x: f32,
        y: f32,
        height: f32,
        text: String,
        role: FontRole,
        size: f32,
        color: RgbaColor,
        underline: bool,
        strike: bool,
    },
    ImageBox {
        rect: LayoutRect,
        url: String,
        alt: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum HitKind {
    Link(String),
    WikiLink(String),
    Tag(String),
    Checkbox { source_byte: usize, checked: bool },
    HeadingFold(usize),
    Image(Range<usize>),
    DiagramZoom(String),
    CodeCopy(String),
    TableCell { block_index: usize, row: usize, col: usize },
    /// 脚注引用（`[1]` 上标）：点击跳转到对应脚注定义块。
    FootnoteRef { source_byte: usize, label: String, number: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HitRegion {
    pub rect: LayoutRect,
    pub kind: HitKind,
}

/// 原文字节偏移 ↔ 块内坐标对照点（供光标绘制与鼠标点击定位）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretAnchor {
    pub source_byte: usize,
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableScroll {
    pub rect: LayoutRect,
    pub content_width: f32,
}

/// 单个排好版的顶层块（坐标相对于块左上角）。
#[derive(Debug, Clone, Default)]
pub struct LaidBlock {
    pub height: f32,
    pub items: Vec<DisplayItem>,
    pub hits: Vec<HitRegion>,
    pub anchors: Vec<CaretAnchor>,
    pub scroller: Option<TableScroll>,
    pub source_range: Range<usize>,
    pub start_line: usize,
    pub block_hash: u64,
    /// 这一块在文档里的序号（折叠、表格单元格的热区按它指回所属的块）。
    pub block_index: usize,
    pub shed: bool,
}

impl LaidBlock {
    /// 同一个块的离屏副本：保留高度、源区间与表格滚动信息，不带图元 / 热区 / 锚点。
    /// 长文档每帧都要靠它算远端块的位置，深拷贝图元再立刻释放是纯浪费。
    pub(crate) fn shed_clone(&self) -> LaidBlock {
        LaidBlock {
            height: self.height,
            items: Vec::new(),
            hits: Vec::new(),
            anchors: Vec::new(),
            scroller: self.scroller.clone(),
            source_range: self.source_range.clone(),
            start_line: self.start_line,
            block_hash: self.block_hash,
            block_index: self.block_index,
            shed: true,
        }
    }

    /// 把这一块记到文档里的新位置上。
    ///
    /// 排版缓存按内容做键：内容没变的块，上面增删过内容之后整体挪了位置；两段内容
    /// 相同的块还会共用同一条缓存。所以缓存命中拿到的块带着的是**上一次排版时**的
    /// 源字节、起始行号和块序号——图元坐标只依赖内容不用动，位置信息在这里换掉。
    ///
    /// 回归：在文档前部插入一段之后，下面各段的行号不跟着变（行号栏显示
    /// `[1, 3, 5]`，应为 `[1, 3, 5, 7]`），点进去、按 ↑↓ 进去时光标落在旧字节上。
    pub(crate) fn relocate(&mut self, block_index: usize, range: &Range<usize>, start_line: usize) {
        let delta = range.start as isize - self.source_range.start as isize;
        let shift = |byte: usize| (byte as isize + delta).max(0) as usize;
        if delta != 0 {
            for a in &mut self.anchors {
                a.source_byte = shift(a.source_byte);
            }
            for hit in &mut self.hits {
                match &mut hit.kind {
                    HitKind::Checkbox { source_byte, .. } | HitKind::FootnoteRef { source_byte, .. } => {
                        *source_byte = shift(*source_byte);
                    }
                    HitKind::Image(r) => *r = shift(r.start)..shift(r.end),
                    _ => {}
                }
            }
        }
        for hit in &mut self.hits {
            match &mut hit.kind {
                HitKind::HeadingFold(bi) => *bi = block_index,
                HitKind::TableCell { block_index: bi, .. } => *bi = block_index,
                _ => {}
            }
        }
        self.source_range = range.clone();
        self.start_line = start_line;
        self.block_index = block_index;
    }

    pub fn shed_items(&mut self) {
        if !self.shed {
            self.items.clear();
            self.items.shrink_to_fit();
            self.hits.clear();
            self.anchors.clear();
            self.shed = true;
        }
    }
}

#[derive(Debug, Clone)]
pub struct OutlineEntry {
    pub level: u8,
    pub text: String,
    pub block_index: usize,
    pub y_top: f32,
    pub source_byte: usize,
}

/// 整篇排好版的文档缓存。
#[derive(Debug, Clone, Default)]
pub struct LaidDocument {
    pub blocks: Vec<LaidBlock>,
    pub tops: Vec<f32>,
    pub total_height: f32,
    pub content_left: f32,
    pub content_width: f32,
    pub outline: Vec<OutlineEntry>,
}

impl LaidDocument {
    /// 返回与 `[y_start, y_end]` 视口相交的顶层块序号范围（O(log n)）。
    pub fn visible_range(&self, y_start: f32, y_end: f32) -> Range<usize> {
        if self.blocks.is_empty() {
            return 0..0;
        }
        let first = self
            .tops
            .partition_point(|&t| t < y_start)
            .saturating_sub(1);
        let last = self
            .tops
            .partition_point(|&t| t <= y_end)
            .min(self.blocks.len());
        first..last.max(first)
    }

    /// 原文字节偏移 → 文档坐标 `(x, y, height)`。
    pub fn byte_to_point(&self, source_byte: usize) -> Option<(f32, f32, f32)> {
        let idx = self
            .blocks
            .partition_point(|b| b.source_range.start <= source_byte)
            .saturating_sub(1);
        let block = self.blocks.get(idx)?;
        let top = *self.tops.get(idx)?;
        if let Some(a) = block
            .anchors
            .iter()
            .min_by_key(|a| a.source_byte.abs_diff(source_byte))
        {
            return Some((self.content_left + a.x, top + a.y, a.h));
        }
        Some((self.content_left, top, 24.0))
    }

    /// 文档坐标 `(x, y)` → 最近原文字节偏移。
    pub fn point_to_byte(&self, x: f32, y: f32) -> Option<usize> {
        if self.blocks.is_empty() {
            return None;
        }
        let idx = self
            .tops
            .partition_point(|&t| t <= y)
            .saturating_sub(1)
            .min(self.blocks.len() - 1);
        let block = &self.blocks[idx];
        let local_x = x - self.content_left;
        let local_y = y - self.tops[idx];
        block
            .anchors
            .iter()
            .min_by(|a, b| {
                let da = ((a.y + a.h * 0.5) - local_y).abs() * 100.0 + (a.x - local_x).abs();
                let db = ((b.y + b.h * 0.5) - local_y).abs() * 100.0 + (b.x - local_x).abs();
                da.total_cmp(&db)
            })
            .map(|a| a.source_byte)
            .or(Some(block.source_range.start))
    }
}
