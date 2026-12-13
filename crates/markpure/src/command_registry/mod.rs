//! 命令注册表：id → 强类型命令 → GPUI 动作 → 加速器 → 菜单标签 → 处理器
//! 的单一 join。默认键位、用户覆盖、加速器翻译、菜单构造和命令执行全部
//! 藏在 seam 之下；调用方只见到稳定的 [`by_id`]、[`bind_user_keymap`]、
//! [`build_native_menus`] 与 `commands_exec::execute_app_command`。

mod actions;
mod effects;
mod join;

pub use actions::*;

use crate::i18n_helpers::tr_map;
use crate::state::MarkPureWindow;
use gpui_kit::{
    App, Focusable as _, KeyBinding as GpuiKeyBinding, KeyBindingContextPredicate, Menu, MenuItem,
    SystemMenuType,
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
        open_modal_with_focus, wysiwyg_copy, wysiwyg_cut, wysiwyg_paste, wysiwyg_select_all,
    };
    use crate::state::MarkPureWindow;
    use crate::toolbar::apply_inline_from_toolbar;

    let mut root = div_root;
    // Escape 收走浮层：模态 / 自动补全弹层打开时关闭它（见 bind_escape_dismissal）。
    use crate::command_registry::actions::DismissOverlay;
    root = root.on_action(cx.listener(|w, _: &DismissOverlay, window, cx| {
        let mut changed = w.active_modal.take().is_some() || w.popup_menu.take().is_some();
        // 没有浮层时 Escape 关闭查找栏，键盘焦点交还编辑区。
        if !changed && w.find_open {
            w.find_open = false;
            w.focus_handle.focus(window, cx);
            changed = true;
        }
        if changed {
            w.popup_selected_idx = 0;
            cx.notify();
        }
    }));
    for e in join::COMMANDS {
        let action = (e.action)();
        // 作用于文档内容的条目（Wysiwyg 作用域）先过一道闸门：焦点在别的文本框里时
        // 让开。键位本身带作用域条件，但原生菜单的快捷键给同一动作另注册了不带条件
        // 的绑定，并且排在输入框自己的同名绑定前面——动作处理器默认停止传播，这里
        // 一执行，输入框的全选 / 复制 / 粘贴 / 撤销就永远轮不到。所以闸门拒绝时还要
        // 把事件继续传下去。源码编辑器自己处理剪贴板的几条同理（见
        // `document_edit_allowed`）。
        let doc_edit = e.scope == join::Scope::Wysiwyg;
        let source_owns = doc_edit
            && matches!(e.handler, join::Handler::Copy | join::Handler::Cut | join::Handler::Paste | join::Handler::SelectAll);
        let allowed = move |w: &MarkPureWindow, window: &gpui_kit::Window, cx: &App| {
            !doc_edit || document_edit_allowed(w, window, cx, source_owns)
        };
        macro_rules! gated {
            ($w:ident, $window:ident, $cx:ident, $run:expr) => {
                if allowed($w, $window, $cx) {
                    $run
                } else {
                    $cx.propagate();
                }
            };
        }
        root = match e.handler {
            join::Handler::AppCommand => {
                let cmd = e.cmd.expect("AppCommand handler must carry a command");
                root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                    gated!(w, window, cx, crate::commands_exec::execute_app_command(w, cmd, window, cx));
                }))
            }
            join::Handler::Inline(marker) => {
                root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                    gated!(w, window, cx, {
                        apply_inline_from_toolbar(w, window, cx, marker);
                        cx.notify();
                    });
                }))
            }
            join::Handler::Copy => root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                gated!(w, window, cx, wysiwyg_copy(w, cx));
            })),
            join::Handler::Cut => root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                gated!(w, window, cx, wysiwyg_cut(w, cx));
            })),
            join::Handler::Paste => root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                gated!(w, window, cx, wysiwyg_paste(w, cx));
            })),
            join::Handler::SelectAll => root.on_boxed_action(&*action, cx.listener(move |w, _: &dyn gpui_kit::Action, window, cx| {
                gated!(w, window, cx, wysiwyg_select_all(w, cx));
            })),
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

/// 焦点是否在某个文本输入框（gpui-component 的 `Input` / 多行 `Editor`）里。
fn text_input_focused(window: &gpui_kit::Window) -> bool {
    window.context_stack().iter().any(|context| context.contains("Input"))
}

/// 文档编辑动作此刻能不能作用到文档上。
///
/// - 焦点不在任何文本框里（所见即所得编辑区，或没有输入框持有焦点）：可以。
/// - 焦点在源码编辑器里：文档的选区跟着源码选区走，格式类的动作照常作用；剪贴板
///   由源码编辑器自己处理（`source_owns`），这里不再做一遍。撤销 / 重做不在此列：
///   两侧共用文档的撤销树（源码区的每次改动都登记进去，工具栏的格式化也在里面），
///   源码编辑器自己的历史不包含工具栏改的那几步，各记各的会出现「加粗之后 ⌘Z
///   撤不掉」。
/// - 焦点在别的文本框（查找栏、命令面板、设置里的输入框……）里：不行。
///
/// 回归：在查找栏里按 ⌘A 全选的是整篇文档；在任意输入框里按 ⌘V 会同时往文档里
/// 粘一份，⌘C 复制走的是文档选区。
fn document_edit_allowed(win: &MarkPureWindow, window: &gpui_kit::Window, cx: &App, source_owns: bool) -> bool {
    if !text_input_focused(window) {
        return true;
    }
    !source_owns && win.source_editor.read(cx).focus_handle(cx).is_focused(window)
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

    /// 只有 Wysiwyg 作用域的条目过闸门；全局面上的条目（保存、面板、视图切换）不受
    /// 焦点位置影响。
    #[test]
    fn only_document_editing_entries_are_guarded() {
        for e in join::COMMANDS {
            let guarded = e.scope == join::Scope::Wysiwyg;
            match e.id {
                "edit.select_all" | "edit.copy" | "edit.paste" | "format.bold" | "edit.undo" => assert!(guarded, "{} 要过闸门", e.id),
                "file.save" | "tools.command_palette" | "edit.find" | "view.toggle_sidebar" => assert!(!guarded, "{} 是全局的", e.id),
                _ => {}
            }
        }
    }

    /// Wysiwyg 作用域的绑定在输入框聚焦的上下文栈里不匹配；`!Input` 这种取反条件
    /// 则直接让绑定失效（菜单快捷键绕过键位这一层，所以处理器另有闸门）。
    #[test]
    fn scope_predicates_against_text_input_focus() {
        let wysiwyg = KeyBindingContextPredicate::parse("MarkPureWysiwyg && vim_mode!=true").unwrap();
        let no_input = KeyBindingContextPredicate::parse("!Input").unwrap();
        let mut editor = gpui_kit::KeyContext::default();
        editor.add("MarkPureWysiwyg");
        let mut root = gpui_kit::KeyContext::default();
        root.add("MarkPure");
        let mut input = gpui_kit::KeyContext::default();
        input.add("Input");

        assert!(wysiwyg.depth_of(&[root.clone(), input.clone()]).is_none(), "查找栏聚焦时编辑类绑定不匹配");
        assert!(wysiwyg.depth_of(&[editor.clone()]).is_some(), "编辑区聚焦时匹配");
        assert!(no_input.depth_of(&[root.clone(), input.clone()]).is_none(), "!Input 在输入框里失效");
        assert!(no_input.depth_of(&[root]).is_some());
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
