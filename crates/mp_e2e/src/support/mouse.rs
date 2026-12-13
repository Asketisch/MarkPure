//! 鼠标与滚轮原语：在所见即所得画布内按坐标点击、拖选、滚动。
//!
//! 坐标有两种写法：相对画布左上角的屏幕像素 `(x, y)`，或源码字节偏移
//! （由排版结果换算成该字在屏幕上的位置）。事件直接分发给窗口，走应用
//! 真实的命中测试与光标定位。

use gpui_kit::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    Point, ScrollDelta, ScrollEvent, px,
};
use markpure::wysiwyg_canvas::pf;

use super::app::E2eApp;

/// `byte` 处这个字在屏幕上的实际宽度：同一行里右边最近的定位点离它的横向距离
/// （行尾、或拿不到定位点时按字号算）。比例字体里拉丁字母比字号窄得多，按字号
/// 折算「字的右半边」会落到下一个字里去。
fn glyph_width(win: &markpure::state::MarkPureWindow, byte: usize) -> f32 {
    let by_size = win.config.editor.font_size as f32;
    let laid = &win.laid_doc;
    let idx = laid.blocks.partition_point(|b| b.source_range.start <= byte).saturating_sub(1);
    let Some(block) = laid.blocks.get(idx) else { return by_size };
    let Some(here) = block.anchors.iter().min_by_key(|a| a.source_byte.abs_diff(byte)) else { return by_size };
    block
        .anchors
        .iter()
        // 同一行（纵坐标相同）里右边最近的那个定位点。
        .filter(|a| (a.y - here.y).abs() < 0.5 && a.x > here.x)
        .map(|a| a.x)
        .fold(None, |nearest: Option<f32>, x| Some(nearest.map_or(x, |n| n.min(x))))
        .map_or(by_size, |next| next - here.x)
}

/// 画布在窗口里的位置与尺寸。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl CanvasRect {
    /// 画布内的相对坐标 → 窗口坐标。
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        gpui_kit::point(px(self.x + x), px(self.y + y))
    }
}

impl E2eApp {
    /// 所见即所得画布（`wysiwyg-stage`）的位置与尺寸；没渲染过画布时为 None。
    pub fn canvas_rect(&mut self) -> Option<CanvasRect> {
        self.read(|win, _| win.last_canvas_bounds.map(|b| CanvasRect {
            x: pf(b.origin.x),
            y: pf(b.origin.y),
            w: pf(b.size.width),
            h: pf(b.size.height),
        }))
    }

    /// 光标行顶边距画布顶部的距离（像素）；本帧没画光标时为 None。
    pub fn caret_from_view_top(&mut self) -> Option<f32> {
        self.pump();
        self.read(|win, _| match (win.last_caret_screen, win.last_canvas_bounds) {
            (Some(c), Some(b)) => Some(c.y - pf(b.origin.y)),
            _ => None,
        })
    }

    /// 当前滚动位置（文档坐标，像素）。
    pub fn scroll_y(&mut self) -> f32 {
        self.read(|win, _| win.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0))
    }

    /// 光标在窗口里的矩形 `(x, y, w, h)`；本帧没画光标时为 None。
    pub fn caret_rect(&mut self) -> Option<(f32, f32, f32, f32)> {
        self.pump();
        self.read(|win, _| win.last_caret_screen.map(|r| (r.x, r.y, r.w, r.h)))
    }

    /// 在画布内 `(x, y)` 处左键单击（相对画布左上角）。
    pub fn click_canvas(&mut self, x: f32, y: f32) -> &mut Self {
        self.click_canvas_with(x, y, Modifiers::default())
    }

    /// 带修饰键单击画布：Shift 扩展选区，Alt 起始列选。
    pub fn click_canvas_with(&mut self, x: f32, y: f32, modifiers: Modifiers) -> &mut Self {
        self.step(format!("click canvas at ({x:.0}, {y:.0}) {modifiers:?}"), move |app| {
            let Some(rect) = app.canvas_rect() else {
                app.trace.fail("canvas is on screen", "no canvas bounds recorded");
            };
            app.with_raw(|window, cx| click(window, cx, rect.at(x, y), modifiers, MouseButton::Left, 1));
            app.pump();
        })
    }

    /// 在画布内 `(x, y)` 处右键单击（弹出编辑器右键菜单）。
    pub fn right_click_canvas(&mut self, x: f32, y: f32) -> &mut Self {
        self.step(format!("right-click canvas at ({x:.0}, {y:.0})"), move |app| {
            let Some(rect) = app.canvas_rect() else {
                app.trace.fail("canvas is on screen", "no canvas bounds recorded");
            };
            app.with_raw(|window, cx| click(window, cx, rect.at(x, y), Modifiers::default(), MouseButton::Right, 1));
            app.pump();
        })
    }

    /// 在画布内 `(x, y)` 处双击（选词）。
    pub fn double_click_canvas(&mut self, x: f32, y: f32) -> &mut Self {
        self.step(format!("double-click canvas at ({x:.0}, {y:.0})"), move |app| {
            let Some(rect) = app.canvas_rect() else {
                app.trace.fail("canvas is on screen", "no canvas bounds recorded");
            };
            app.with_raw(|window, cx| {
                let at = rect.at(x, y);
                click(window, cx, at, Modifiers::default(), MouseButton::Left, 1);
                click(window, cx, at, Modifiers::default(), MouseButton::Left, 2);
            });
            app.pump();
        })
    }

    /// 点击某个源码字节对应的排版位置。`frac` 是在该字宽度里的横向比例：
    /// `0.0` 点在字的最左缘，`0.9` 点在字的右半边。
    pub fn click_byte(&mut self, byte: usize, frac: f32) -> &mut Self {
        self.step(format!("click at byte {byte} ({frac:.1})"), move |app| {
            // 先渲染一帧：刚打开 / 刚切过来的文档要排完版才有坐标。
            app.pump();
            let target = app.read(|win, _| {
                let rect = win.last_canvas_bounds.map(|b| CanvasRect {
                    x: pf(b.origin.x),
                    y: pf(b.origin.y),
                    w: pf(b.size.width),
                    h: pf(b.size.height),
                })?;
                let scroll = win.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0);
                let (x, y, h) = win.laid_doc.byte_to_point(byte)?;
                Some((rect, x + glyph_width(win, byte) * frac, y + h * 0.5 - scroll))
            });
            let Some((rect, x, y)) = target else {
                app.trace.fail(format!("byte {byte} is laid out"), "byte_to_point returned None");
            };
            app.with_raw(|window, cx| click(window, cx, rect.at(x, y), Modifiers::default(), MouseButton::Left, 1));
            app.pump();
        })
    }

    /// 在两个源码字节之间拖选：从 `from` 字符左缘往右 `from_frac` 个字宽处按下，拖到
    /// `to` 字符左缘往右 `to_frac` 个字宽处松开。比手算坐标稳：字宽随字体变。
    pub fn drag_bytes(&mut self, from: usize, from_frac: f32, to: usize, to_frac: f32) -> &mut Self {
        self.step(format!("drag byte {from} → {to}"), move |app| {
            app.pump();
            let point_at = |app: &mut E2eApp, byte: usize, frac: f32| {
                app.read(|win, _| {
                    let scroll = win.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0);
                    let (x, y, h) = win.laid_doc.byte_to_point(byte)?;
                    Some((x + glyph_width(win, byte) * frac, y + h * 0.5 - scroll))
                })
            };
            let (Some(a), Some(b)) = (point_at(app, from, from_frac), point_at(app, to, to_frac)) else {
                app.trace.fail(format!("bytes {from} and {to} are laid out"), "byte_to_point returned None");
            };
            app.drag_canvas(a, b);
        })
    }

    /// 在画布内按住左键从 `from` 拖到 `to`（拖选）。
    pub fn drag_canvas(&mut self, from: (f32, f32), to: (f32, f32)) -> &mut Self {
        self.step(format!("drag canvas ({}, {}) → ({}, {})", from.0, from.1, to.0, to.1), move |app| {
            let Some(rect) = app.canvas_rect() else {
                app.trace.fail("canvas is on screen", "no canvas bounds recorded");
            };
            app.with_raw(|window, cx| {
                let (a, b) = (rect.at(from.0, from.1), rect.at(to.0, to.1));
                let plain = Modifiers::default();
                mouse(window, cx, PlatformInput::MouseMove(MouseMoveEvent { position: a, pressed_button: None, modifiers: plain }));
                mouse(window, cx, PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: a,
                    modifiers: plain,
                    click_count: 1,
                    first_mouse: false,
                }));
                // 先回到起点：按下与首个移动事件位置相同会让部分平台判定为未拖动。
                mouse(window, cx, PlatformInput::MouseMove(MouseMoveEvent { position: a, pressed_button: Some(MouseButton::Left), modifiers: plain }));
                for step in 1..=8 {
                    let t = step as f32 / 8.0;
                    let at = gpui_kit::point(
                        px(pf(a.x) + (pf(b.x) - pf(a.x)) * t),
                        px(pf(a.y) + (pf(b.y) - pf(a.y)) * t),
                    );
                    mouse(window, cx, PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), modifiers: plain }));
                }
                mouse(window, cx, PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: b, modifiers: plain, click_count: 1 }));
            });
            app.pump();
        })
    }

    /// 上一帧画出的、类型名以 `kind` 开头的热区（`Checkbox`、`HeadingFold`、
    /// `TableCell`…），位置相对画布左上角。
    pub fn hit_rects(&mut self, kind: &str) -> Vec<CanvasRect> {
        self.pump();
        self.read(|win, _| {
            let (ox, oy) = win.last_canvas_bounds.map(|b| (pf(b.origin.x), pf(b.origin.y))).unwrap_or((0.0, 0.0));
            win.last_paint_hits
                .iter()
                .filter(|h| format!("{:?}", h.kind).starts_with(kind))
                .map(|h| CanvasRect { x: h.screen_rect.x - ox, y: h.screen_rect.y - oy, w: h.screen_rect.w, h: h.screen_rect.h })
                .collect()
        })
    }

    /// 点击第 `index` 个这类热区的中心（相对画布的坐标要加上画布在窗口里的位置）。
    pub fn click_hit(&mut self, kind: &'static str, index: usize) -> &mut Self {
        let (rects, canvas) = { let rects = self.hit_rects(kind); (rects, self.canvas_rect()) };
        self.step(format!("click {kind} hit #{index}"), move |app| {
            let target = canvas.zip(rects.get(index).copied()).map(|(c, r)| c.at(r.x + r.w * 0.5, r.y + r.h * 0.5));
            match target {
                Some(at) => app.with_raw(|window, cx| click(window, cx, at, Modifiers::default(), MouseButton::Left, 1)),
                None => app.trace.fail(format!("{kind} hit #{index} exists"), format!("只画出 {} 个 {kind} 热区", rects.len())),
            }
            app.pump();
        })
    }

    /// 上一帧排版的文档总高度（像素）。
    pub fn doc_height(&mut self) -> f32 {
        self.pump();
        self.read(|win, _| win.laid_doc.total_height)
    }

    /// 在画布上滚动鼠标滚轮：`dy` 是手指向下滚动的像素量（内容上移）。
    pub fn scroll_canvas(&mut self, dy: f32) -> &mut Self {
        self.step(format!("scroll canvas by {dy:.0}px"), move |app| {
            let Some(rect) = app.canvas_rect() else {
                app.trace.fail("canvas is on screen", "no canvas bounds recorded");
            };
            let at = rect.at(rect.w * 0.5, rect.h * 0.5);
            app.with_raw(|window, cx| {
                mouse(window, cx, PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers: Modifiers::default() }));
                // 应用的约定：`scroll_y += -delta.y`，所以向下滚动是负的 delta。
                mouse(window, cx, PlatformInput::Scroll(ScrollEvent {
                    position: at,
                    delta: ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(-dy))),
                    modifiers: Modifiers::default(),
                    ..Default::default()
                }));
            });
            app.pump();
        })
    }
}

/// 一次完整的「移到位置 → 按下 → 抬起」；`count` 是连击次数。
fn click(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App, at: Point<Pixels>, modifiers: Modifiers, button: MouseButton, count: usize) {
    mouse(window, cx, PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers }));
    mouse(window, cx, PlatformInput::MouseDown(MouseDownEvent {
        button,
        position: at,
        modifiers,
        click_count: count,
        first_mouse: false,
    }));
    mouse(window, cx, PlatformInput::MouseUp(MouseUpEvent { button, position: at, modifiers, click_count: count }));
}

fn mouse(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App, event: PlatformInput) {
    window.dispatch_event(event, cx);
}
