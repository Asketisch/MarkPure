//! MarkPure pure-Rust GPU-accelerated desktop entry point.

use gpui_kit::{
    AppContext as _, Bounds, TaskExt, WindowBounds, WindowOptions, application, open_window, px,
    size,
};
use markpure::actions::{bind_user_keymap, build_native_menus};
use markpure::state::MarkPureWindow;
use mt_core::config::AppConfig;
use mt_core::i18n::{get_translations, resolve_locale};
use mt_core::keymap::load_keybindings;

fn main() {
    let bindings = load_keybindings();
    let startup_cfg = AppConfig::load(&AppConfig::config_path());
    let startup_locale = resolve_locale(startup_cfg.language.as_deref());
    let startup_tr = get_translations(startup_locale);

    application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::component::set_locale(startup_locale);
            bind_user_keymap(&bindings, cx);
            cx.set_menus(build_native_menus(&startup_tr));

            let bounds = Bounds::centered(None, size(px(1240.0), px(820.0)), cx);
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };
            open_window(opts, cx, |window, cx| {
                cx.new(|cx| {
                    let win = MarkPureWindow::new(None, window, cx);
                    win.start_background_loop(window, cx);
                    win
                })
            })
            .detach_and_log_err(cx);
        });
}
