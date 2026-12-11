//! 书签持久化。存储细节（配置目录、原子写、损坏恢复、序列化、加锁、
//! ID/时间戳）全部由 `store` 深模块拥有；这里只保留书签字段与搜索谓词。

mod store;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use store::PersistedStore;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Bookmark not found")]
    NotFound,
    #[error("Invalid ID")]
    InvalidId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub path: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub created_at: u64,
    pub updated_at: u64,
    /// 多根目录工作区：该书签所属的 `WorkspaceRoot.id`。
    /// `#[serde(default)]` 让旧 `bookmarks.json` 仍可加载。
    #[serde(default)]
    pub workspace_root_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BookmarkStore {
    pub bookmarks: Vec<Bookmark>,
}

const FILE_NAME: &str = "bookmarks.json";
const COLLECTION_KEY: &str = "bookmarks";

/// 磁盘存储入口（配置目录解析由 `dirs.rs` 负责）。
fn disk_store() -> PersistedStore<Bookmark> {
    PersistedStore::disk(FILE_NAME, COLLECTION_KEY)
}

/// 获取书签文件的路径（兼容公共入口，签名不变）。
pub fn bookmarks_path() -> PathBuf {
    disk_store().path()
}

/// 加载所有书签。
pub fn load_bookmarks() -> Result<Vec<Bookmark>, Error> {
    load_store(&bookmarks_path()).map(|s| s.bookmarks)
}

/// 保存所有书签（原子写入，见 `store`）。
pub fn save_bookmarks(bookmarks: &[Bookmark]) -> Result<(), Error> {
    save_store(&bookmarks_path(), bookmarks)
}

/// 加载指定路径的书签库。损坏文件先隔离备份再返回空库。
pub(crate) fn load_store(path: &Path) -> Result<BookmarkStore, Error> {
    let bookmarks = PersistedStore::<Bookmark>::at(path, COLLECTION_KEY).load()?;
    Ok(BookmarkStore { bookmarks })
}

/// 原子保存到指定路径。
pub(crate) fn save_store(path: &Path, bookmarks: &[Bookmark]) -> Result<(), Error> {
    PersistedStore::<Bookmark>::at(path, COLLECTION_KEY).save(bookmarks)
}

/// 生成新书签 ID（兼容公共入口，签名不变）。
pub fn generate_id() -> String {
    store::generate_id()
}

// 真实修改路径：三个变更都走 `PersistedStore::mutate`，
// 因此磁盘与内存后端共享同一份逻辑。

fn add_in(
    store: &PersistedStore<Bookmark>,
    path: &str,
    title: &str,
    tags: Vec<String>,
    workspace_root_id: Option<&str>,
) -> Result<Bookmark, Error> {
    store.mutate(|bookmarks| {
        let now = store::now_secs();
        let bookmark = Bookmark {
            id: store::generate_id(),
            path: path.to_string(),
            title: title.to_string(),
            description: String::new(),
            tags,
            created_at: now,
            updated_at: now,
            workspace_root_id: workspace_root_id.map(String::from),
        };
        bookmarks.push(bookmark.clone());
        Ok(bookmark)
    })
}

fn update_in(
    store: &PersistedStore<Bookmark>,
    id: &str,
    title: Option<&str>,
    description: Option<&str>,
    tags: Option<Vec<String>>,
) -> Result<Bookmark, Error> {
    store.mutate(|bookmarks| {
        let bookmark = bookmarks.iter_mut().find(|b| b.id == id).ok_or(Error::NotFound)?;
        if let Some(t) = title {
            bookmark.title = t.to_string();
        }
        if let Some(d) = description {
            bookmark.description = d.to_string();
        }
        if let Some(t) = tags {
            bookmark.tags = t;
        }
        bookmark.updated_at = store::now_secs();
        Ok(bookmark.clone())
    })
}

fn remove_in(store: &PersistedStore<Bookmark>, id: &str) -> Result<bool, Error> {
    store.mutate(|bookmarks| {
        let initial_len = bookmarks.len();
        bookmarks.retain(|b| b.id != id);
        if bookmarks.len() == initial_len {
            return Err(Error::NotFound);
        }
        Ok(true)
    })
}

/// 添加新书签（公共签名不变）。
pub fn add_bookmark(
    path: &str,
    title: &str,
    tags: Vec<String>,
    workspace_root_id: Option<&str>,
) -> Result<Bookmark, Error> {
    add_in(&disk_store(), path, title, tags, workspace_root_id)
}

/// 更新书签（公共签名不变）。
pub fn update_bookmark(
    id: &str,
    title: Option<&str>,
    description: Option<&str>,
    tags: Option<Vec<String>>,
) -> Result<Bookmark, Error> {
    update_in(&disk_store(), id, title, description, tags)
}

/// 删除书签（公共签名不变）。
pub fn remove_bookmark(id: &str) -> Result<bool, Error> {
    remove_in(&disk_store(), id)
}

/// 按 ID 获取书签。
pub fn get_bookmark(id: &str) -> Result<Bookmark, Error> {
    load_bookmarks()?
        .into_iter()
        .find(|b| b.id == id)
        .ok_or(Error::NotFound)
}

/// 搜索谓词：标题 / 路径 / 标签的包含匹配（不区分大小写）。
fn matches_query(bookmark: &Bookmark, query_lower: &str) -> bool {
    bookmark.title.to_lowercase().contains(query_lower)
        || bookmark.path.to_lowercase().contains(query_lower)
        || bookmark.tags.iter().any(|t| t.to_lowercase().contains(query_lower))
}

/// 按查询条件搜索书签。
pub fn search_bookmarks(query: &str) -> Result<Vec<Bookmark>, Error> {
    let query_lower = query.to_lowercase();
    Ok(load_bookmarks()?
        .into_iter()
        .filter(|b| matches_query(b, &query_lower))
        .collect())
}

/// 按标签获取书签。
pub fn get_bookmarks_by_tag(tag: &str) -> Result<Vec<Bookmark>, Error> {
    let tag_lower = tag.to_lowercase();
    Ok(load_bookmarks()?
        .into_iter()
        .filter(|b| b.tags.iter().any(|t| t.to_lowercase() == tag_lower))
        .collect())
}

/// 获取所有不重复的标签。
pub fn get_all_tags() -> Result<Vec<String>, Error> {
    let mut tags: Vec<String> = load_bookmarks()?
        .into_iter()
        .flat_map(|b| b.tags)
        .collect();
    tags.sort();
    tags.dedup();
    Ok(tags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_id() {
        assert_ne!(generate_id(), generate_id());
    }

    #[test]
    fn add_bookmark_records_workspace_root_id() {
        // 通过内存后端走真实修改路径，不再只是构造结构体做断言。
        let store = PersistedStore::<Bookmark>::memory(COLLECTION_KEY);
        let bm = add_in(&store, "/p", "t", vec![], Some("root-A")).unwrap();
        assert_eq!(bm.workspace_root_id.as_deref(), Some("root-A"));
        let loaded = store.load().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].workspace_root_id.as_deref(), Some("root-A"));
    }

    #[test]
    fn mutation_path_is_testable_with_in_memory_store() {
        // add / update / remove 共享的 mutate 路径可在内存中完整验证。
        let store = PersistedStore::<Bookmark>::memory(COLLECTION_KEY);
        let bm = add_in(&store, "/a.md", "title", vec!["tag".into()], None).unwrap();
        let updated = update_in(&store, &bm.id, Some("new"), Some("desc"), None).unwrap();
        assert_eq!(updated.title, "new");
        assert_eq!(updated.description, "desc");
        let loaded = store.load().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title, "new");
        assert!(remove_in(&store, &bm.id).unwrap());
        assert!(store.load().unwrap().is_empty());
        assert!(matches!(remove_in(&store, &bm.id), Err(Error::NotFound)));
    }

    #[test]
    fn legacy_json_loads_without_field() {
        let json = r#"{
            "id": "old",
            "path": "/x/a.md",
            "title": "old",
            "description": "",
            "tags": [],
            "created_at": 0,
            "updated_at": 0
        }"#;
        let bm: Bookmark = serde_json::from_str(json).expect("legacy JSON should parse");
        assert_eq!(bm.workspace_root_id, None);
    }

    #[test]
    fn corrupted_store_recovers_with_backup() {
        let dir = std::env::temp_dir().join(format!("markpure-bookmark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("bookmarks.json");
        std::fs::write(&p, "{ truncated json").unwrap();

        let store = load_store(&p).expect("corrupt file must recover, not error");
        assert!(store.bookmarks.is_empty(), "recovered store should be empty");
        assert!(!p.exists(), "corrupt original should be moved aside");
        let backed_up = std::fs::read_dir(&dir)
            .unwrap()
            .any(|e| e.unwrap().file_name().to_string_lossy().starts_with("bookmarks.json.corrupt-"));
        assert!(backed_up, "corrupt file should be kept as a backup");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_store_is_atomic_roundtrip() {
        let dir = std::env::temp_dir().join(format!("markpure-bookmark-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("bookmarks.json");

        let bm = Bookmark {
            id: "abc".into(),
            path: "/p".into(),
            title: "t".into(),
            description: String::new(),
            tags: vec!["x".into()],
            created_at: 1,
            updated_at: 2,
            workspace_root_id: None,
        };
        save_store(&p, std::slice::from_ref(&bm)).unwrap();
        let store = load_store(&p).unwrap();
        assert_eq!(store.bookmarks.len(), 1);
        assert_eq!(store.bookmarks[0].id, bm.id);
        assert_eq!(store.bookmarks[0].tags, vec!["x".to_string()]);
        assert!(!dir.join(".bookmarks.json.tmp").exists(), "tmp file left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
