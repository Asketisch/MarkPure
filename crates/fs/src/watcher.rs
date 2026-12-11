//! 文件变更通知：OS 事件 → 受影响根/文档决策的唯一翻译处。
//! `notify` 回调与调用方（按原始拼写登记根和打开文件）是 seam 两端的适配器；
//! 决策逻辑、种类映射与路径改写都是无头纯逻辑，可直接测试。

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

/// 与 OS 事件种类解耦的变更种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
    Modified,
    Created,
    Deleted,
}

impl ChangeKind {
    /// notify 事件种类映射；无关事件（访问、其他）返回 `None`。
    pub fn from_notify(kind: &EventKind) -> Option<Self> {
        match kind {
            EventKind::Modify(_) => Some(Self::Modified),
            EventKind::Create(_) => Some(Self::Created),
            EventKind::Remove(_) => Some(Self::Deleted),
            _ => None,
        }
    }

    pub fn from_kind_label(s: &str) -> Option<Self> {
        match s {
            "modified" => Some(Self::Modified),
            "created" => Some(Self::Created),
            "deleted" => Some(Self::Deleted),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Modified => "modified",
            Self::Created => "created",
            Self::Deleted => "deleted",
        }
    }
}

/// 一次根登记：用户拼写路径 + 规范化路径 + 工作区 id。
/// host 按原始拼写登记根目录与打开文档，OS 侧报告规范化路径，
/// 两者在这里配对，避免 `poll_background_events` 用裸字符串比较。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootRegistration {
    pub workspace_id: String,
    pub user_path: String,
    pub canonical_path: String,
}

impl RootRegistration {
    pub fn new(workspace_id: impl Into<String>, user_path: &Path) -> Self {
        let user = user_path.to_string_lossy().to_string();
        let canonical = std::fs::canonicalize(user_path)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| user.clone());
        Self::from_parts(workspace_id, user, canonical)
    }

    pub fn from_parts(
        workspace_id: impl Into<String>,
        user_path: impl Into<String>,
        canonical_path: impl Into<String>,
    ) -> Self {
        Self {
            workspace_id: workspace_id.into(),
            user_path: user_path.into(),
            canonical_path: canonical_path.into(),
        }
    }
}

/// 变更通知的最终决策：属于哪个根，以及按用户拼写回写的文档路径。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChangeDecision {
    pub workspace_id: String,
    pub path: String,
    pub kind: ChangeKind,
}

/// 前缀必须落在路径边界，否则 `/proj` 会错误匹配 `/proj2/...`。
fn under(prefix: &str, path: &str) -> bool {
    path == prefix
        || (path.starts_with(prefix)
            && path.as_bytes().get(prefix.len()).is_some_and(|b| *b == b'/'))
}

/// 把 OS 报告路径改写成用户拼写路径，并返回命中的根（最长前缀优先）。
pub fn decide_change(
    registrations: &[RootRegistration],
    event_path: &str,
    kind: ChangeKind,
) -> Option<FileChangeDecision> {
    let mut best: Option<(usize, FileChangeDecision)> = None;
    for reg in registrations {
        let mapped = if under(&reg.canonical_path, event_path) {
            Some(format!("{}{}", reg.user_path, &event_path[reg.canonical_path.len()..]))
        } else if under(&reg.user_path, event_path) {
            Some(event_path.to_string())
        } else {
            None
        };
        if let Some(path) = mapped {
            let prefix_len = reg.canonical_path.len().max(reg.user_path.len());
            if best.as_ref().is_none_or(|(n, _)| prefix_len > *n) {
                best = Some((prefix_len, FileChangeDecision {
                    workspace_id: reg.workspace_id.clone(),
                    path,
                    kind,
                }));
            }
        }
    }
    best.map(|(_, decision)| decision)
}

/// 把 notify 事件翻译为对外发布的变更通知。
pub fn translate_os_event(
    registrations: &[RootRegistration],
    fallback_workspace_id: &str,
    event: Event,
) -> Vec<FileChangeEvent> {
    let Some(kind) = ChangeKind::from_notify(&event.kind) else { return vec![]; };
    event
        .paths
        .into_iter()
        .map(|p| {
            let raw = p.to_string_lossy().to_string();
            match decide_change(registrations, &raw, kind) {
                Some(d) => FileChangeEvent {
                    workspace_id: d.workspace_id,
                    path: d.path,
                    kind: kind.as_str().to_string(),
                },
                None => FileChangeEvent {
                    workspace_id: fallback_workspace_id.to_string(),
                    path: raw,
                    kind: kind.as_str().to_string(),
                },
            }
        })
        .collect()
}

/// 文件变更事件
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChangeEvent {
    /// 该变更发生所在工作区根的稳定 id。
    pub workspace_id: String,
    pub path: String,
    pub kind: String, // "modified" | "created" | "deleted"
}

/// 用于管理多个监视器的文件监视句柄
pub struct FileWatcher {
    watchers: Arc<Mutex<HashMap<String, WatcherHandle>>>,
}

struct WatcherHandle {
    #[allow(dead_code)]
    watcher: RecommendedWatcher,
}

impl FileWatcher {
    pub fn new() -> Self {
        Self {
            watchers: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// 监视目录变更，返回接收文件变更事件的 channel 接收端。
    /// 回调只做翻译；判定规则在 [`translate_os_event`] 中。
    pub fn watch(&mut self, path: &Path, id: String) -> Result<Receiver<FileChangeEvent>, String> {
        let (tx, rx) = channel();
        let registration = RootRegistration::new(id.clone(), path);
        let fallback_id = id.clone();

        let mut watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    for change in translate_os_event(
                        std::slice::from_ref(&registration),
                        &fallback_id,
                        event,
                    ) {
                        if tx.send(change.clone()).is_err() {
                            eprintln!("[FileWatcher] receiver dropped, event dropped: {}", change.path);
                        }
                    }
                }
            },
            Config::default(),
        )
        .map_err(|e| e.to_string())?;

        watcher
            .watch(path, RecursiveMode::Recursive)
            .map_err(|e| e.to_string())?;

        let handle = WatcherHandle { watcher };
        self.watchers.lock().unwrap_or_else(|p| p.into_inner()).insert(id.clone(), handle);

        Ok(rx)
    }

    /// 停止监视目录
    pub fn unwatch(&mut self, id: &str) {
        self.watchers.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
    }

    /// 若给定工作区 id 有活动的监视器则返回 true。
    pub fn has_watcher(&self, id: &str) -> bool {
        self.watchers.lock().unwrap_or_else(|p| p.into_inner()).contains_key(id)
    }

    /// 返回所有当前活动监视器的 id。
    pub fn active_workspace_ids(&self) -> Vec<String> {
        self.watchers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .keys()
            .cloned()
            .collect()
    }
}

impl Default for FileWatcher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_change_event_carries_workspace_id() {
        let ev = FileChangeEvent {
            workspace_id: "root-abc".to_string(),
            path: "/tmp/x.md".to_string(),
            kind: "modified".to_string(),
        };
        let json = serde_json::to_string(&ev).unwrap();
        let back: FileChangeEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back.workspace_id, "root-abc");
        assert_eq!(back.path, "/tmp/x.md");
        assert_eq!(back.kind, "modified");
    }

    #[test]
    fn unwatch_drops_workspace_id() {
        let mut w = FileWatcher::new();
        let dir = tempdir_unique("watcher-test");
        let rx = w.watch(&dir, "root-a".into()).unwrap();
        assert!(w.has_watcher("root-a"));
        w.unwatch("root-a");
        assert!(!w.has_watcher("root-a"));
        drop(rx);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn prefix_decision_respects_path_boundary() {
        let regs = [
            RootRegistration::from_parts("proj", "/proj", "/private/proj"),
            RootRegistration::from_parts("proj2", "/proj2", "/private/proj2"),
        ];
        let d = decide_change(&regs, "/private/proj2/notes/a.md", ChangeKind::Modified).unwrap();
        assert_eq!(d.workspace_id, "proj2");
        assert_eq!(d.path, "/proj2/notes/a.md");
        let d = decide_change(&regs, "/private/proj/a.md", ChangeKind::Deleted).unwrap();
        assert_eq!(d.workspace_id, "proj");
        assert_eq!(d.path, "/proj/a.md");
        assert!(decide_change(&regs, "/private/project/x.md", ChangeKind::Modified).is_none());
    }

    #[test]
    fn kind_mapping_covers_only_document_changes() {
        use notify::event::ModifyKind;
        assert_eq!(
            ChangeKind::from_notify(&EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Any))),
            Some(ChangeKind::Modified)
        );
        assert_eq!(
            ChangeKind::from_notify(&EventKind::Create(notify::event::CreateKind::File)),
            Some(ChangeKind::Created)
        );
        assert_eq!(
            ChangeKind::from_notify(&EventKind::Remove(notify::event::RemoveKind::File)),
            Some(ChangeKind::Deleted)
        );
        assert_eq!(ChangeKind::from_notify(&EventKind::Access(notify::event::AccessKind::Read)), None);
        assert_eq!(ChangeKind::from_kind_label("deleted"), Some(ChangeKind::Deleted));
    }

    #[test]
    fn canonical_and_user_paths_pair_without_a_real_watcher() {
        let reg = RootRegistration::from_parts("root", "/proj", "/private/proj");
        let event = Event {
            kind: EventKind::Modify(notify::event::ModifyKind::Name(notify::event::RenameMode::Any)),
            paths: vec![Path::new("/private/proj/sub/a.md").to_path_buf()],
            attrs: Default::default(),
        };
        let out = translate_os_event(std::slice::from_ref(&reg), "root", event);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].workspace_id, "root");
        assert_eq!(out[0].path, "/proj/sub/a.md");
        assert_eq!(out[0].kind, "modified");
    }

    fn tempdir_unique(label: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("markpure-fs-{}-{}", label, std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}
