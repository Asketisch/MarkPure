//! 工作区转移：意图 → 无头计划 → 完整效果，应用到窗口的所有步骤
//! （配置、按根展开、hub 索引、标签页、最近文件、会话与主题覆写）
//! 集中在这里。旧的散落调用点只负责产生意图。

mod plan;

use crate::commands_exec::open_path_in_manager;
use crate::state::{MarkPureWindow, ModalKind, now_ms};
use gpui_kit::Context;

pub use plan::{OpenTabInfo, WorkspaceEffect, WorkspaceIntent, WorkspaceSnapshot, plan};

fn snapshot_from(win: &MarkPureWindow) -> WorkspaceSnapshot {
    WorkspaceSnapshot::new(
        win.config.workspace_roots().to_vec(),
        win.config.active_workspace_root_id.clone(),
        win.config.expanded_dirs.clone(),
        win.show_hidden_files,
        win.config.recent_files.clone(),
        win.manager
            .tabs
            .iter()
            .filter_map(|t| {
                t.document.path().map(|p| OpenTabInfo {
                    id: t.id.clone(),
                    path: p.to_string_lossy().to_string(),
                    dirty: t.document.is_dirty(),
                })
            })
            .collect(),
    )
}

fn write_back(win: &mut MarkPureWindow, snapshot: &WorkspaceSnapshot) {
    win.config.workspace_roots = snapshot.roots.clone();
    win.config.active_workspace_root_id = snapshot.active_root_id.clone();
    win.config.expanded_dirs = snapshot.expanded.clone();
    win.show_hidden_files = snapshot.show_hidden;
    win.config.recent_files = snapshot.recent_files.clone();
}

/// 统一入口：调用方只传意图，不再手工拼装保存/索引/主题/标签步骤。
pub fn apply(
    win: &mut MarkPureWindow,
    intent: WorkspaceIntent,
    mut window: Option<&mut gpui_kit::Window>,
    cx: &mut Context<MarkPureWindow>,
) {
    let mut snapshot = snapshot_from(win);
    let effects = plan(&mut snapshot, intent);
    write_back(win, &snapshot);
    for effect in effects {
        match effect {
            WorkspaceEffect::SaveConfig => win.save_config_default(),
            WorkspaceEffect::SyncRoots => {
                win.hub.sync_roots(win.config.workspace_roots(), 6, win.show_hidden_files);
            }
            WorkspaceEffect::RefreshRoot(id) => {
                if let Some(root) = win.config.workspace_roots().iter().find(|r| r.id == id).cloned() {
                    win.hub.refresh_root(&root, 6, win.show_hidden_files);
                }
            }
            WorkspaceEffect::RebuildTheme => win.rebuild_theme(cx),
            WorkspaceEffect::OpenPath(path) => {
                if let Some(w) = window.as_deref_mut() {
                    open_path_in_manager(win, std::path::Path::new(&path), w, cx);
                }
            }
            WorkspaceEffect::SaveSession => win.save_session_tabs(),
            WorkspaceEffect::RefreshSpellcheck => win.refresh_spellcheck(),
            WorkspaceEffect::SyncSourceEditor => {
                if let Some(w) = window.as_deref_mut() {
                    win.sync_source_editor_from_tab(w, cx);
                }
            }
            WorkspaceEffect::SetStatus(status) => win.status_message = Some(status),
            WorkspaceEffect::ReloadTab(id) => {
                let active = win.manager.active_tab_id.as_deref() == Some(id.as_str());
                if let Some(tab) = win.manager.tabs.iter_mut().find(|t| t.id == id) {
                    let _ = tab.reload_from_disk(now_ms());
                }
                // 重载的是活动标签页：源码区、拼写检查与视口一并跟上。
                if active {
                    win.caret_seen = None;
                    win.refresh_spellcheck();
                    if let Some(w) = window.as_deref_mut() {
                        win.sync_source_editor_from_tab(w, cx);
                    }
                }
            }
            WorkspaceEffect::MarkConflict(id) => {
                if let Some(tab) = win.manager.tabs.iter_mut().find(|t| t.id == id) {
                    tab.external_conflict = true;
                }
                if win.active_modal.is_none() {
                    win.active_modal = Some(ModalKind::ExternalConflict(id));
                }
            }
        }
    }
    cx.notify();
}

/// 供尚无 GPUI 窗口的调用点（如纯配置变更）使用的无头入口。
pub fn plan_only(win: &MarkPureWindow, intent: WorkspaceIntent) -> (WorkspaceSnapshot, Vec<WorkspaceEffect>) {
    let mut snapshot = snapshot_from(win);
    let effects = plan(&mut snapshot, intent);
    (snapshot, effects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn snapshot_surfaces_per_root_expansion_without_flat_duplicate() {
        let snapshot = WorkspaceSnapshot::new(
            vec![],
            None,
            HashMap::from([("r".into(), vec!["/proj/a".into()])]),
            false,
            vec![],
            vec![],
        );
        assert_eq!(snapshot.expanded.len(), 1);
        assert_eq!(snapshot.expanded["r"], vec!["/proj/a".to_string()]);
    }
}
