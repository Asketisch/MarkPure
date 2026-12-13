//! 通用桌面 UI 原语：Lucide SVG 图标、统一风格工具栏图标按钮、分隔线、键盘快捷键徽章与可拖拽面板分割条。

use crate::theme_bridge::{mix_rgba, rgba_to_hsla};
use gpui_kit::{
    App, ClickEvent, Hsla, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, SharedString, Styled, TestSupportExt as _, Window,
    component::{Icon, Sizable as _, button::{Button, ButtonVariants as _}, h_flex},
    div, px,
};
use mt_core::theme::ResolvedTheme;

/// 渲染 `gpui-kit-assets` 中的 Lucide 矢量图标（如 `"bold"` → `"icons/bold.svg"`）。
pub fn svg_icon(name: &str, size_px: f32, color: Hsla) -> Icon {
    Icon::default()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .with_size(px(size_px))
        .text_color(color)
}

/// 把一个自身不能登记的控件（如 `Button`）包进带 id 的容器并登记给端到端驱动器；
/// 点容器中心即命中它。生产构建里登记是空操作，容器不改变布局。
pub fn observed(id: impl Into<SharedString>, child: impl IntoElement) -> impl IntoElement {
    div().id(id.into()).test_support().child(child)
}

/// 工具栏/标题栏统一 28×28 扁平图标按钮（支持柔和强调淡底、激活态与原生 Tooltip）。
pub fn icon_btn(
    id: impl Into<SharedString>,
    icon_name: &str,
    tooltip: impl Into<SharedString>,
    active: bool,
    theme: &ResolvedTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let icon_col = if active {
        rgba_to_hsla(theme.accent)
    } else {
        rgba_to_hsla(theme.text_secondary)
    };
    let bg_base = if active {
        rgba_to_hsla(mix_rgba(theme.accent, theme.bg_secondary, 0.2))
    } else {
        gpui_kit::transparent_black()
    };
    let button_id = id.into();
    // `Button` 构建器本身不是可登记元素；外包一层 `<id>-hit` 容器登记给端到端
    // 驱动器，点容器中心即命中按钮。
    div()
        .id(SharedString::from(format!("{button_id}-hit")))
        .test_support()
        .child(
            Button::new(button_id)
                .compact()
                .ghost()
                .w(px(28.0))
                .h(px(28.0))
                .rounded_md()
                .bg(bg_base)
                .icon(svg_icon(icon_name, 15.0, icon_col))
                .tooltip(tooltip)
                .on_click(on_click),
        )
}

/// 紧凑 24×24 辅助图标按钮（用于侧边栏标题、标签新建、检视器关闭、顶底跳转等）。
pub fn mini_icon_btn(
    id: impl Into<SharedString>,
    icon_name: &str,
    tooltip: impl Into<SharedString>,
    active: bool,
    theme: &ResolvedTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let icon_col = if active {
        rgba_to_hsla(theme.accent)
    } else {
        rgba_to_hsla(theme.text_secondary)
    };
    let bg_base = if active {
        rgba_to_hsla(mix_rgba(theme.accent, theme.bg_secondary, 0.18))
    } else {
        gpui_kit::transparent_black()
    };
    Button::new(id.into())
        .compact()
        .ghost()
        .w(px(24.0))
        .h(px(24.0))
        .rounded_md()
        .bg(bg_base)
        .icon(svg_icon(icon_name, 13.5, icon_col))
        .tooltip(tooltip.into())
        .on_click(on_click)
}

/// 工具栏 1px × 18px 竖向细分隔线。
pub fn tb_divider(theme: &ResolvedTheme) -> impl IntoElement {
    div()
        .w(px(1.0))
        .h(px(18.0))
        .mx_1()
        .bg(rgba_to_hsla(theme.border))
}

/// 键盘快捷键 `<kbd>` 键帽徽章。
pub fn kbd_chip(label: impl Into<SharedString>, theme: &ResolvedTheme) -> impl IntoElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .border_1()
        .border_color(rgba_to_hsla(theme.border))
        .bg(rgba_to_hsla(theme.bg_secondary))
        .text_color(rgba_to_hsla(theme.text_secondary))
        .text_xs()
        .child(label.into())
}

/// 可拖拽面板竖向分割条（4px 命中宽，悬停/拖拽时显示强调色）。
pub fn v_resize_handle(
    id: impl Into<SharedString>,
    dragging: bool,
    theme: &ResolvedTheme,
    on_mouse_down: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let base_col = rgba_to_hsla(theme.border);
    let accent_col = rgba_to_hsla(theme.accent);
    div()
        .id(id.into())
        .w(px(4.0))
        .h_full()
        .cursor_col_resize()
        .flex()
        .justify_center()
        .bg(if dragging { accent_col } else { gpui_kit::transparent_black() })
        .hover(move |s| s.bg(accent_col))
        .child(div().w(px(1.0)).h_full().bg(if dragging { accent_col } else { base_col }))
        .on_mouse_down(MouseButton::Left, on_mouse_down)
}

/// 侧边栏/检视器统一的分区标题栏。
pub fn panel_header_row(
    title: impl Into<SharedString>,
    icon_name: &str,
    theme: &ResolvedTheme,
) -> gpui_kit::Div {
    h_flex()
        .gap_1p5()
        .items_center()
        .child(svg_icon(icon_name, 13.5, rgba_to_hsla(theme.text_secondary)))
        .child(
            div()
                .text_xs()
                .text_color(rgba_to_hsla(theme.text_secondary))
                .child(title.into()),
        )
}
