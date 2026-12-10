//! 命令注册表：id → 强类型命令 → GPUI 动作 → 加速器 → 菜单标签 → 处理器
//! 的单一 join。默认键位、用户覆盖、加速器翻译、菜单构造和命令执行全部
//! 藏在 seam 之下；调用方只见到稳定的 [`by_id`]、[`bind_user_keymap`]、
//! [`build_native_menus`] 与 `commands_exec::execute_app_command`。

mod actions;
mod effects;
mod join;

pub use actions::*;

use crate::i18n_helpers::tr_map;
use gpui_kit::{
    App, KeyBinding as GpuiKeyBinding, KeyBindingContextPredicate, Menu, MenuItem, SystemMenuType,
};
use mt_core::keymap::{KeyBinding as CfgKeyBinding, default_accelerator};
use std::collections::HashMap;
use std::rc::Rc;

pub use effects::{
    CommandState, DialogKind, Effect, ExportKind, FocusField, ImageChange, TabEdit, interpret,
};

/// 把 join 里的 handler 种类接到 GPUI 动作注册上：菜单、按键与
/// `on_action` 监听共用这一张表，`menu_actions_wiring` 只是薄适配。
/// 动作类型在循环里是动态的，因此走 `on_boxed_action`；视图状态经
/// `cx.listener` 进入，这里先产出 `Fn(&dyn Action, &mut Window, &mut App)`。
pub fn register_join_actions(
    div_root: gpui_kit::Stateful<gpui_kit::Div>,
    cx: &gpui_kit::Context<crate::state::MarkPureWindow>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    use gpui_kit::{AppContext as _, InteractiveElement as _, TaskExt as _};
    use crate::commands_exec::{
        apply_inline_from_toolbar, open_modal_with_focus, wysiwyg_copy, wysiwyg_cut, wysiwyg_paste,
        wysiwyg_select_all,
    };
    use crate::state::MarkPureWindow;

    let mut root = div_root;
    // Escape 收走浮层：模态 / 自动补全弹层打开时关闭它（见 bind_escape_dismissal）。
    use crate::command_registry::actions::DismissOverlay;
    root = root.on_action(cx.listener(|w, _: &DismissOverlay, _, cx| {
        let changed = w.active_modal.take().is_some() || w.popup_menu.take().is_some();
        if changed {
            w.popup_selected_idx = 0;
            cx.notify();
        }
    }));
    for e in join::COMMANDS {
        let action = (e.action)();
        root = match e.handler {
            join::Handler::AppCommand => {
                let cmd = e.cmd.expect("AppCommand handler must carry a command");
                root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                    crate::commands_exec::execute_app_command(w, cmd, window, cx);
                }))
            }
            join::Handler::Inline(marker) => {
                root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, _, cx| {
                    apply_inline_from_toolbar(w, marker);
                    cx.notify();
                }))
            }
            join::Handler::Copy => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| wysiwyg_copy(w, cx))),
            join::Handler::Cut => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| wysiwyg_cut(w, cx))),
            join::Handler::Paste => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| wysiwyg_paste(w, cx))),
            join::Handler::SelectAll => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| wysiwyg_select_all(w, cx))),
            join::Handler::ToggleTabBar => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| {
                w.show_tab_bar = !w.show_tab_bar;
                cx.notify();
            })),
            join::Handler::ToggleToolbar => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| {
                w.show_toolbar = !w.show_toolbar;
                cx.notify();
            })),
            join::Handler::ToggleStatusBar => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| {
                w.show_status_bar = !w.show_status_bar;
                cx.notify();
            })),
            join::Handler::Palette => {
                root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, window, cx| {
                    open_modal_with_focus(w, crate::state::ModalKind::CommandPalette, window, cx);
                }))
            }
            join::Handler::NewWindow => root.on_boxed_action(&*action, |_, _, cx| {
                gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |w, cx| {
                    cx.new(|cx| MarkPureWindow::new(None, w, cx))
                })
                .detach_and_log_err(cx);
            }),
            join::Handler::Quit => root.on_boxed_action(&*action, cx.listener(|w, _: &dyn gpui_kit::Action, _, cx| {
                w.save_session_tabs();
                cx.quit();
            })),
        };
    }
    root
}

/// 一个 id（含历史别名）对应的强类型命令。
pub fn by_id(id: &str) -> Option<mp_editor::AppCommand> {
    join::entry_for_id(id).and_then(|e| e.cmd)
}

pub(crate) fn action_for_id(id: &str) -> Option<Box<dyn gpui_kit::Action>> {
    join::entry_for_id(id).map(|e| (e.action)())
}

/// 配置风格加速器 → GPUI 风格加速器。
pub fn to_gpui_accelerator(raw: &str) -> String {
    raw.split('+')
        .map(|seg| match seg.trim().to_ascii_lowercase().as_str() {
            "cmdorctrl" => if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }.to_string(),
            "cmd" | "super" => "cmd".to_string(),
            "ctrl" | "control" => "ctrl".to_string(),
            "alt" | "option" => "alt".to_string(),
            "shift" => "shift".to_string(),
            "escape" | "esc" => "escape".to_string(),
            "enter" | "return" => "enter".to_string(),
            "arrowup" => "up".to_string(),
            "arrowdown" => "down".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// 静态默认键位：完全由 join 表与 core-lib 的默认加速器表推导。
///
/// Wysiwyg 作用域的绑定额外带 `vim_mode!=true`：Vim 模式下，Escape、
/// 方向键等加速器让位给 Vim 状态机（动作在 GPUI 的 bubble 相位默认
/// `stop_propagation`，会抢在 root 的 key listener 之前，Vim 收不到按键）。
pub fn static_keybindings(cx: &App) -> Vec<GpuiKeyBinding> {
    join::COMMANDS
        .iter()
        .filter_map(|e| {
            let key = e.accel_key?;
            let raw = default_accelerator(key)?;
            let keystrokes = to_gpui_accelerator(raw);
            let context = match e.scope {
                join::Scope::Global => None,
                join::Scope::Wysiwyg => KeyBindingContextPredicate::parse(
                    "MarkPureWysiwyg && vim_mode!=true",
                )
                .ok()
                .map(Rc::new),
            };
            GpuiKeyBinding::load(&keystrokes, (e.action)(), context, false, None, cx).ok()
        })
        .collect()
}

/// Escape 的全局动作键位：模态（QuickSwitcher、命令面板、设置……）与弹层
/// 打开时收走 Escape。输入框组件会在 bubble 相位消费按键，root 的
/// key listener 收不到——必须走动作路径。处理器在 `register_join_actions`
/// 里以 `on_action` 挂到根元素（与其它 join 动作同一路径）。
fn bind_escape_dismissal(cx: &mut App) {
    use crate::command_registry::actions::DismissOverlay;
    // Vim 模式下 Escape 归 Vim 状态机（退出 Insert/Visual）；
    // 浮层关闭走 vim 的 ex/可视化语义与 root key listener。
    let context = KeyBindingContextPredicate::parse("vim_mode!=true").ok().map(Rc::new);
    let Ok(kb) = GpuiKeyBinding::load("escape", Box::new(DismissOverlay), context, false, None, cx) else {
        return;
    };
    cx.bind_keys([kb]);
}

/// 用户覆盖接在静态默认之后，GPUI 以后绑定优先。
/// 同样带 `vim_mode!=true`：用户改键的命令（undo、save 等）在 Vim 模式下
/// 让 Vim 状态机先处理；非 Vim 专属命令仍可经命令面板/菜单触达。
pub fn bind_user_keymap(bindings: &[CfgKeyBinding], cx: &mut App) {
    let mut keys = static_keybindings(cx);
    for b in bindings {
        let (Some(acc), Some(action)) = (&b.accelerator, action_for_id(&b.id)) else {
            continue;
        };
        let ks = to_gpui_accelerator(acc);
        let context = KeyBindingContextPredicate::parse("vim_mode!=true").ok().map(Rc::new);
        if let Ok(kb) = GpuiKeyBinding::load(&ks, action, context, false, None, cx) {
            keys.push(kb);
        }
    }
    cx.bind_keys(keys);
    bind_escape_dismissal(cx);
}

/// 原生菜单栏：遍历布局槽位并按 join 取动作与本地化标签。
pub fn build_native_menus(tr: &HashMap<String, String>) -> Vec<Menu> {
    join::MENUS
        .iter()
        .map(|layout| {
            let name = tr_map(tr, layout.name_key, layout.name_fallback).to_string();
            let items = layout.slots.iter().filter_map(|slot| match slot {
                join::MenuSlot::Separator => Some(MenuItem::separator()),
                join::MenuSlot::Services => Some(MenuItem::os_submenu(
                    tr_map(tr, "menu.services", "Services").to_string(),
                    SystemMenuType::Services,
                )),
                join::MenuSlot::Action(id) => join::entry_for_id(id).map(|e| {
                    let (key, fallback) = e.menu.expect("menu slot must carry a label");
                    // `MenuItem::action` only accepts a concrete `impl Action`; the join
                    // stores boxed actions, so build the public variant directly.
                    MenuItem::Action {
                        name: tr_map(tr, key, fallback).to_string().into(),
                        action: (e.action)(),
                        os_action: None,
                        checked: false,
                        disabled: false,
                    }
                }),
            });
            Menu::new(name).items(items.collect::<Vec<_>>())
        })
        .collect()
}

/// 返回 join 中某条命令的加速器键（供设置界面/测试观察，不影响 UI）。
pub fn accelerator_key(id: &str) -> Option<&'static str> {
    join::entry_for_id(id).and_then(|e| e.accel_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mp_editor::{COMMAND_CATALOG, AppCommand};

    #[test]
    fn every_catalog_id_has_one_join_entry() {
        for d in COMMAND_CATALOG {
            let entry = join::entry_for_id(d.id)
                .unwrap_or_else(|| panic!("catalog id {} missing from command join", d.id));
            assert_eq!(entry.cmd, Some(d.cmd), "id {} maps to wrong command", d.id);
            assert_eq!(entry.id, d.id, "id {} is an alias, not canonical", d.id);
        }
    }

    #[test]
    fn historical_aliases_resolve_to_single_command() {
        assert_eq!(by_id("edit.find_replace"), Some(AppCommand::EditReplace));
        assert_eq!(by_id("edit.replace"), Some(AppCommand::EditReplace));
        assert_eq!(by_id("view.cycle_theme"), Some(AppCommand::ThemeCycle));
        assert_eq!(by_id("theme.cycle"), Some(AppCommand::ThemeCycle));
        assert_eq!(by_id("workspace.search"), Some(AppCommand::SearchWorkspace));
        assert_eq!(by_id("view.source_mode"), Some(AppCommand::ViewToggleSourceMode));
        assert_eq!(by_id("undoTree.go_to_parent"), Some(AppCommand::UndoTreeGoToParent));
        assert_eq!(by_id("undoTree.prune_current"), Some(AppCommand::UndoTreePruneCurrent));
        assert_eq!(by_id("not.a.command"), None);
    }

    #[test]
    fn default_accelerators_are_unique_per_scope() {
        let mut seen = HashMap::new();
        for e in join::COMMANDS {
            let Some(key) = e.accel_key else { continue; };
            // keymap 对该 key 返回 None（如 `format.bold` 的 ⌘B 归侧栏）＝未绑定，跳过。
            let Some(raw) = default_accelerator(key) else { continue; };
            let accel = to_gpui_accelerator(raw);
            let scope_key = (accel.clone(), e.scope);
            if let Some(prev) = seen.insert(scope_key, e.id) {
                panic!("duplicate accelerator {accel} for {prev} and {}", e.id);
            }
        }
    }

    #[test]
    fn sidebar_owns_cmd_b_and_bold_has_none() {
        let sidebar = join::entry_for_id("view.toggle_sidebar").unwrap();
        let bold = join::entry_for_id("format.bold").unwrap();
        assert_eq!(
            default_accelerator(sidebar.accel_key.unwrap()),
            Some("CmdOrCtrl+B")
        );
        assert_eq!(bold.accel_key.and_then(default_accelerator), None);
    }

    #[test]
    fn every_menu_slot_resolves_to_an_action_and_handler() {
        for layout in join::MENUS {
            for slot in layout.slots {
                if let join::MenuSlot::Action(id) = slot {
                    let e = join::entry_for_id(id)
                        .unwrap_or_else(|| panic!("menu slot {id} has no join entry"));
                    assert!(e.menu.is_some(), "menu slot {id} has no label");
                    let _ = (e.action)();
                }
            }
        }
    }

    #[test]
    fn every_action_id_has_canonical_entry() {
        for e in join::COMMANDS {
            assert!(!e.id.is_empty());
            for alias in e.aliases {
                assert_ne!(*alias, e.id, "alias equals canonical id");
            }
        }
    }
}
