//! 工作区转移的无头核心：所有变更以意图进入，按不变量推进快照，
//! 并一次性产出完整的后续步骤列表（防止调用方手工拼装时漏步）。

use mt_core::workspace_root::WorkspaceRoot;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTabInfo {
    pub id: String,
    pub path: String,
    pub dirty: bool,
}

/// 无头快照：配置、按根展开、标签页路径都在这里，不依赖 GPUI。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSnapshot {
    pub roots: Vec<WorkspaceRoot>,
    pub active_root_id: Option<String>,
    pub expanded: HashMap<String, Vec<String>>,
    pub show_hidden: bool,
    pub recent_files: Vec<String>,
    pub open_tabs: Vec<OpenTabInfo>,
}

impl WorkspaceSnapshot {
    pub fn new(
        roots: Vec<WorkspaceRoot>,
        active_root_id: Option<String>,
        expanded: HashMap<String, Vec<String>>,
        show_hidden: bool,
        recent_files: Vec<String>,
        open_tabs: Vec<OpenTabInfo>,
    ) -> Self {
        Self { roots, active_root_id, expanded, show_hidden, recent_files, open_tabs }
    }

    /// 根节点被移除或磁盘上删除后，清理任何悬空展开记录。
    /// 判断用路径边界，避免 `/proj` 误伤 `/proj2/...`。
    pub fn prune_orphans(&mut self) {
        let root_ids: Vec<String> = self.roots.iter().map(|r| r.id.clone()).collect();
        self.expanded.retain(|id, _| root_ids.contains(id));
        let root_paths: Vec<&str> = self.roots.iter().map(|r| r.path.as_str()).collect();
        for paths in self.expanded.values_mut() {
            paths.retain(|p| root_paths.iter().any(|root| under_root(root, p)));
        }
        self.open_tabs.retain(|t| root_paths.iter().any(|root| under_root(root, &t.path)));
    }
}

fn under_root(root: &str, path: &str) -> bool {
    path == root
        || (path.starts_with(root)
            && path.as_bytes().get(root.len()).is_some_and(|b| *b == b'/'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceIntent {
    AddRoot { root: WorkspaceRoot },
    RemoveRoot { id: String },
    RemoveActiveRoot,
    ActivateRoot { id: String },
    CycleActiveRoot,
    ToggleHidden,
    ToggleExpanded { root_id: String, path: String },
    FileCreated { path: String, root_id: String },
    FolderCreated { path: String },
    Renamed { old: String, new: String },
    Deleted { path: String },
    RecentFile { path: String },
    ClearRecentFiles,
    ExternalChange { workspace_id: String, path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceEffect {
    SaveConfig,
    SyncRoots,
    RebuildTheme,
    RefreshRoot(String),
    OpenPath(String),
    SaveSession,
    RefreshSpellcheck,
    SyncSourceEditor,
    SetStatus(String),
    ReloadTab(String),
    MarkConflict(String),
}

/// 单一决策函数：任何意图都走这里，保证步骤不被漏掉。
pub fn plan(state: &mut WorkspaceSnapshot, intent: WorkspaceIntent) -> Vec<WorkspaceEffect> {
    use WorkspaceEffect as E;
    use WorkspaceIntent as I;
    match intent {
        I::AddRoot { root } => {
            if state.roots.iter().any(|r| r.path == root.path) {
                return vec![];
            }
            let id = root.id.clone();
            if state.active_root_id.is_none() {
                state.active_root_id = Some(id);
            }
            state.roots.push(root);
            vec![E::SaveConfig, E::SyncRoots, E::RebuildTheme]
        }
        I::RemoveActiveRoot => match state.active_root_id.clone() {
            Some(id) => plan(state, I::RemoveRoot { id }),
            None => vec![],
        },
        I::RemoveRoot { id } => {
            let before = state.roots.len();
            state.roots.retain(|r| r.id != id);
            if state.roots.len() == before {
                return vec![];
            }
            state.expanded.remove(&id);
            if state.active_root_id.as_deref() == Some(id.as_str()) {
                state.active_root_id = state.roots.first().map(|r| r.id.clone());
            }
            state.prune_orphans();
            vec![E::SaveConfig, E::SyncRoots, E::RebuildTheme]
        }
        I::ActivateRoot { id } => {
            if !state.roots.iter().any(|r| r.id == id) {
                return vec![];
            }
            state.active_root_id = Some(id);
            vec![E::SaveConfig, E::RebuildTheme, E::SyncRoots]
        }
        I::CycleActiveRoot => {
            let next = state.roots.iter().position(|r| Some(&r.id) == state.active_root_id.as_ref())
                .map(|i| (i + 1) % state.roots.len());
            let Some(idx) = next else { return vec![]; };
            state.active_root_id = Some(state.roots[idx].id.clone());
            vec![E::SaveConfig, E::RebuildTheme, E::SyncRoots]
        }
        I::ToggleHidden => {
            state.show_hidden = !state.show_hidden;
            vec![E::SaveConfig, E::SyncRoots]
        }
        I::ToggleExpanded { root_id, path } => {
            let bucket = state.expanded.entry(root_id).or_default();
            if let Some(i) = bucket.iter().position(|p| p == &path) {
                bucket.remove(i);
            } else {
                bucket.push(path);
            }
            vec![E::SaveConfig]
        }
        I::FileCreated { path, root_id } => {
            state.recent_files.retain(|p| p != &path);
            state.recent_files.insert(0, path.clone());
            state.recent_files.truncate(10);
            vec![
                E::RefreshRoot(root_id), E::SyncRoots, E::OpenPath(path), E::SaveConfig,
                E::SaveSession, E::RefreshSpellcheck, E::SyncSourceEditor,
            ]
        }
        I::FolderCreated { .. } => {
            vec![E::SyncRoots, E::SaveConfig]
        }
        I::Renamed { old, new } => {
            for bucket in state.expanded.values_mut() {
                for p in bucket.iter_mut() {
                    if p == &old { *p = new.clone(); }
                    else if let Some(rest) = p.strip_prefix(&old)
                        && rest.starts_with('/') { *p = format!("{new}{rest}"); }
                }
            }
            state.recent_files.iter_mut().for_each(|p| if p == &old { *p = new.clone() });
            vec![E::SyncRoots, E::SaveConfig]
        }
        I::Deleted { path } => {
            for bucket in state.expanded.values_mut() {
                bucket.retain(|p| p != &path && !p.starts_with(&format!("{path}/")));
            }
            state.recent_files.retain(|p| p != &path);
            vec![E::SyncRoots, E::SaveConfig]
        }
        I::RecentFile { path } => {
            state.recent_files.retain(|p| p != &path);
            state.recent_files.insert(0, path.clone());
            state.recent_files.truncate(10);
            vec![E::SaveConfig, E::SaveSession, E::RefreshSpellcheck, E::SyncSourceEditor]
        }
        I::ClearRecentFiles => {
            state.recent_files.clear();
            vec![E::SaveConfig]
        }
        I::ExternalChange { workspace_id, path } => {
            let mut fx = vec![E::RefreshRoot(workspace_id)];
            for tab in state.open_tabs.iter().filter(|t| t.path == path) {
                if tab.dirty {
                    fx.push(E::MarkConflict(tab.id.clone()));
                } else {
                    fx.push(E::ReloadTab(tab.id.clone()));
                    fx.push(E::SetStatus(format!("Reloaded: {path}")));
                }
            }
            fx
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(id: &str, path: &str) -> WorkspaceRoot {
        WorkspaceRoot { id: id.into(), path: path.into(), name: id.into(), added_at: 0 }
    }

    fn snapshot() -> WorkspaceSnapshot {
        WorkspaceSnapshot::new(
            vec![root("a", "/proj"), root("b", "/proj2")],
            Some("a".into()),
            HashMap::from([
                ("a".to_string(), vec!["/proj/docs".to_string(), "/proj2/docs".to_string()]),
                ("b".to_string(), vec!["/proj2/notes".to_string()]),
            ]),
            false,
            vec![],
            vec![OpenTabInfo { id: "t1".into(), path: "/proj/x.md".into(), dirty: false }],
        )
    }

    #[test]
    fn removing_root_clears_orphaned_expansion_and_keeps_prefix_neighbour() {
        let mut s = snapshot();
        let fx = plan(&mut s, WorkspaceIntent::RemoveRoot { id: "a".into() });
        assert_eq!(s.roots.len(), 1);
        assert_eq!(s.active_root_id.as_deref(), Some("b"));
        assert!(!s.expanded.contains_key("a"));
        // /proj2 的展开记录属于根 b，不受 /proj 移除影响。
        assert_eq!(s.expanded["b"], vec!["/proj2/notes".to_string()]);
        assert_eq!(fx, vec![WorkspaceEffect::SaveConfig, WorkspaceEffect::SyncRoots, WorkspaceEffect::RebuildTheme]);
    }

    #[test]
    fn removing_root_prunes_paths_outside_remaining_roots() {
        let mut s = snapshot();
        s.expanded.insert("b".into(), vec!["/proj2/notes".into(), "/proj/ghost".into()]);
        plan(&mut s, WorkspaceIntent::RemoveRoot { id: "a".into() });
        assert_eq!(s.expanded["b"], vec!["/proj2/notes".to_string()]);
        assert!(!s.open_tabs.iter().any(|t| t.path == "/proj/x.md"));
    }

    #[test]
    fn no_intent_drops_required_steps() {
        let mut s = snapshot();
        let add = plan(&mut s, WorkspaceIntent::AddRoot { root: root("c", "/third") });
        assert_eq!(add, vec![WorkspaceEffect::SaveConfig, WorkspaceEffect::SyncRoots, WorkspaceEffect::RebuildTheme]);
        let cycle = plan(&mut s, WorkspaceIntent::CycleActiveRoot);
        assert_eq!(cycle, vec![WorkspaceEffect::SaveConfig, WorkspaceEffect::RebuildTheme, WorkspaceEffect::SyncRoots]);
        assert_eq!(s.active_root_id.as_deref(), Some("b"));
        let created = plan(&mut s, WorkspaceIntent::FileCreated { path: "/proj/new.md".into(), root_id: "a".into() });
        assert!(created.contains(&WorkspaceEffect::SyncRoots));
        assert!(created.contains(&WorkspaceEffect::OpenPath("/proj/new.md".into())));
        assert!(created.contains(&WorkspaceEffect::SaveSession));
    }

    #[test]
    fn external_change_routes_by_document_state() {
        let mut s = snapshot();
        s.open_tabs.push(OpenTabInfo { id: "t2".into(), path: "/proj/y.md".into(), dirty: true });
        let fx = plan(&mut s, WorkspaceIntent::ExternalChange { workspace_id: "a".into(), path: "/proj/y.md".into() });
        assert_eq!(fx[0], WorkspaceEffect::RefreshRoot("a".into()));
        assert!(fx.contains(&WorkspaceEffect::MarkConflict("t2".into())));
        let fx = plan(&mut s, WorkspaceIntent::ExternalChange { workspace_id: "a".into(), path: "/proj/x.md".into() });
        assert!(fx.contains(&WorkspaceEffect::ReloadTab("t1".into())));
    }

    #[test]
    fn toggle_expanded_is_per_root() {
        let mut s = snapshot();
        plan(&mut s, WorkspaceIntent::ToggleExpanded { root_id: "b".into(), path: "/proj2/new".into() });
        assert_eq!(s.expanded["b"], vec!["/proj2/notes".to_string(), "/proj2/new".to_string()]);
        assert!(!s.expanded["a"].contains(&"/proj2/new".to_string()));
    }
}
