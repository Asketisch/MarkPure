//! MarkPure pure-Rust GPU-accelerated desktop library root.

pub mod actions;
pub mod app_window;
pub mod command_registry;
pub mod commands_exec;
pub mod context_menus;
pub mod editor_pane;
pub mod empty_state;
pub mod i18n_helpers;
pub mod ime_and_popups;
pub mod menu_actions_wiring;
pub mod modals;
mod modals_dialogs;
mod modals_prompts;
mod popup_state;
pub mod outline_window;
pub mod panels_left;
pub mod panels_right;
pub mod panels_right_extra;
pub mod picker;
pub mod settings_modal;
pub mod state;
mod state_layout;
mod state_source_sync;
pub mod state_types;
pub mod caret_nav;
pub mod status_bar;
pub mod theme_bridge;
pub mod toolbar;
pub mod ui_chrome;
pub mod welcome;
pub mod wysiwyg_gutter;
pub mod wysiwyg_hits;
pub mod workspace_transitions;
pub mod wysiwyg_canvas;
pub mod wysiwyg_measurer;

pub fn app_title() -> &'static str {
    "MarkPure"
}
