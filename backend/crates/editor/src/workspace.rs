//! 多根目录工作区管理器：文件树、防抖监听、全文搜索/两步替换预览、标签与反向链接索引、快速切换及工作区主题覆写。

use bookmark::{Bookmark, add_bookmark, load_bookmarks, remove_bookmark};
use fs::{FileChangeEvent, FileEntry, FileWatcher, walk_directory};
use markdown::{extract_tags, extract_wikilinks};
use mt_core::config::AppConfig;
use mt_core::theme::{ThemeColors, apply_workspace_css_vars};
use mt_core::workspace_root::WorkspaceRoot;
use search::{ReplacePreview, ReplaceSummary, SearchOptions, SearchResult, preview_replace, replace_in_files, search_workspace};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

#[derive(Debug, Clone)]
pub struct TagOccurrence {
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct BacklinkHit {
    pub source_file: String,
    pub line: usize,
    pub snippet: String,
    pub alias: Option<String>,
}

/// 统一管理多根工作区状态与索引缓存。
pub struct WorkspaceHub {
    pub trees: HashMap<String, Vec<FileEntry>>,
    pub all_files: Vec<String>,
    pub tags: BTreeMap<String, Vec<TagOccurrence>>,
    watcher: FileWatcher,
    receivers: Vec<Receiver<FileChangeEvent>>,
}

impl Default for WorkspaceHub {
    fn default() -> Self {
        Self {
            trees: HashMap::new(),
            all_files: Vec::new(),
            tags: BTreeMap::new(),
            watcher: FileWatcher::new(),
            receivers: Vec::new(),
        }
    }
}

impl WorkspaceHub {
    /// 同步配置中的所有工作区根目录、文件树、标签索引及文件监听。
    pub fn sync_roots(&mut self, roots: &[WorkspaceRoot], depth: u32, show_hidden: bool) {
        self.trees.clear();
        self.all_files.clear();
        self.watcher = FileWatcher::new();
        self.receivers.clear();

        for r in roots {
            let path = Path::new(&r.path);
            if let Ok(entries) = walk_directory(path, depth, show_hidden) {
                Self::collect_flat_files(&entries, &mut self.all_files);
                self.trees.insert(r.id.clone(), entries);
            }
            if let Ok(rx) = self.watcher.watch(path, r.id.clone()) {
                self.receivers.push(rx);
            }
        }
        self.rebuild_tag_index();
    }

    pub fn refresh_root(&mut self, root: &WorkspaceRoot, depth: u32, show_hidden: bool) {
        if let Ok(entries) = walk_directory(Path::new(&root.path), depth, show_hidden) {
            self.trees.insert(root.id.clone(), entries);
            self.all_files.clear();
            for tree in self.trees.values() {
                Self::collect_flat_files(tree, &mut self.all_files);
            }
            self.rebuild_tag_index();
        }
    }

    fn collect_flat_files(entries: &[FileEntry], out: &mut Vec<String>) {
        for e in entries {
            if e.is_dir {
                Self::collect_flat_files(&e.children, out);
            } else {
                out.push(e.path.clone());
            }
        }
    }

    /// 排空底层文件监听通道里的变更事件（不阻塞 UI 线程）。
    pub fn poll_file_events(&mut self) -> Vec<FileChangeEvent> {
        let mut events = Vec::new();
        for rx in &self.receivers {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        events
    }

    /// 扫描工作区全部 Markdown 文件建立 `#tag` 聚合索引。
    pub fn rebuild_tag_index(&mut self) {
        self.tags.clear();
        for p in &self.all_files {
            if !is_markdown_path(p) {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(p) else { continue; };
            for (li, line) in content.lines().enumerate() {
                for tag in extract_tags(line) {
                    self.tags
                        .entry(tag.name)
                        .or_default()
                        .push(TagOccurrence {
                            file: p.clone(),
                            line: li + 1,
                        });
                }
            }
        }
    }

    /// 扫描工作区查找引用到 `target_note` 的全部反向链接 `[[target_note]]`。
    pub fn find_backlinks(&self, target_path_or_name: &str) -> Vec<BacklinkHit> {
        let target_stem = Path::new(target_path_or_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(target_path_or_name)
            .to_ascii_lowercase();
        if target_stem.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for p in &self.all_files {
            if !is_markdown_path(p) || p == target_path_or_name {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(p) else { continue; };
            for (li, line) in content.lines().enumerate() {
                for wl in extract_wikilinks(line) {
                    let link_stem = Path::new(&wl.page)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&wl.page)
                        .to_ascii_lowercase();
                    if link_stem == target_stem {
                        hits.push(BacklinkHit {
                            source_file: p.clone(),
                            line: li + 1,
                            snippet: line.trim().to_string(),
                            alias: wl.alias,
                        });
                    }
                }
            }
        }
        hits
    }

    /// 快速切换栏（`Cmd+P`）模糊匹配：优先最近打开文件，再按文件名匹配评分排序。
    pub fn quick_switcher(&self, query: &str, recent_files: &[String]) -> Vec<String> {
        let q = query.trim().to_ascii_lowercase();
        let mut candidates: Vec<(i32, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for r in recent_files {
            if seen.insert(r.clone()) {
                let score = fuzzy_score(r, &q, 100);
                if score >= 0 {
                    candidates.push((score, r.clone()));
                }
            }
        }
        for f in &self.all_files {
            if is_markdown_path(f) && seen.insert(f.clone()) {
                let score = fuzzy_score(f, &q, 0);
                if score >= 0 {
                    candidates.push((score, f.clone()));
                }
            }
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        candidates.into_iter().take(60).map(|(_, p)| p).collect()
    }

    /// 工作区搜索（支持单个活动根目录或全部已打开根目录）。
    pub fn search_roots(
        &self,
        cfg: &AppConfig,
        all_roots: bool,
        query: &str,
        options: &SearchOptions,
    ) -> Result<SearchResult, String> {
        let roots: Vec<&WorkspaceRoot> = if all_roots {
            cfg.workspace_roots().iter().collect()
        } else {
            cfg.get_active_workspace_root().into_iter().collect()
        };
        let mut combined = SearchResult {
            matches: Vec::new(),
            total_files: 0,
            total_matches: 0,
            truncated: false,
        };
        let mut files = std::collections::HashSet::new();
        for r in roots {
            let res = search_workspace(&PathBuf::from(&r.path), query, options)
                .map_err(|e| e.to_string())?;
            for m in res.matches {
                files.insert(m.file.clone());
                combined.matches.push(m);
            }
            combined.truncated |= res.truncated;
        }
        combined.total_matches = combined.matches.len();
        combined.total_files = files.len();
        Ok(combined)
    }

    /// 两步工作区替换 —— 第一步：无副作用预览全部待变更行。
    pub fn preview_workspace_replace(
        &self,
        cfg: &AppConfig,
        all_roots: bool,
        query: &str,
        replacement: &str,
        options: &SearchOptions,
    ) -> Result<Vec<ReplacePreview>, String> {
        let roots: Vec<&WorkspaceRoot> = if all_roots {
            cfg.workspace_roots().iter().collect()
        } else {
            cfg.get_active_workspace_root().into_iter().collect()
        };
        let mut out = Vec::new();
        for r in roots {
            let part = preview_replace(&PathBuf::from(&r.path), query, replacement, options)?;
            out.extend(part);
        }
        Ok(out)
    }

    /// 两步工作区替换 —— 第二步：执行批量写入。
    pub fn execute_workspace_replace(
        &self,
        cfg: &AppConfig,
        all_roots: bool,
        query: &str,
        replacement: &str,
        options: &SearchOptions,
    ) -> Result<ReplaceSummary, String> {
        let roots: Vec<&WorkspaceRoot> = if all_roots {
            cfg.workspace_roots().iter().collect()
        } else {
            cfg.get_active_workspace_root().into_iter().collect()
        };
        let mut merged = ReplaceSummary {
            results: Vec::new(),
            total_files_modified: 0,
            total_replacements: 0,
        };
        for r in roots {
            let s = replace_in_files(&PathBuf::from(&r.path), query, replacement, options)?;
            merged.total_files_modified += s.total_files_modified;
            merged.total_replacements += s.total_replacements;
            merged.results.extend(s.results);
        }
        Ok(merged)
    }

    /// 加载 `<workspace_root>/.markpure/theme.json` 与 `.markpure/styles/*.css` 自定义变量并叠加以应用主题覆写。
    pub fn resolve_workspace_theme(&self, root_path: Option<&str>, base: &ThemeColors) -> ThemeColors {
        let mut colors = base.clone();
        let Some(rp) = root_path else {
            return colors;
        };
        let mp_dir = Path::new(rp).join(".markpure");
        let theme_json = mp_dir.join("theme.json");
        if let Ok(raw) = std::fs::read_to_string(&theme_json)
            && let Ok(parsed) = serde_json::from_str::<ThemeColors>(&raw)
        {
            colors = parsed;
        }
        let styles_dir = mp_dir.join("styles");
        if let Ok(rd) = std::fs::read_dir(&styles_dir) {
            for ent in rd.flatten() {
                if ent.path().extension().and_then(|e| e.to_str()) == Some("css")
                    && let Ok(css) = std::fs::read_to_string(ent.path())
                {
                    let _ = apply_workspace_css_vars(&mut colors, &css);
                }
            }
        }
        colors
    }

    pub fn list_bookmarks(&self) -> Vec<Bookmark> {
        load_bookmarks().unwrap_or_default()
    }

    pub fn add_bookmark(&self, path: &str, title: &str, root_id: Option<&str>) -> Result<Bookmark, String> {
        add_bookmark(path, title, Vec::new(), root_id).map_err(|e| e.to_string())
    }

    pub fn remove_bookmark(&self, id: &str) -> Result<bool, String> {
        remove_bookmark(id).map_err(|e| e.to_string())
    }
}

fn is_markdown_path(p: &str) -> bool {
    matches!(
        Path::new(p).extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("md" | "markdown" | "mdx" | "txt")
    )
}

fn fuzzy_score(path: &str, q: &str, base_bonus: i32) -> i32 {
    if q.is_empty() {
        return base_bonus;
    }
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_ascii_lowercase();
    if name == q {
        return base_bonus + 500;
    }
    if name.starts_with(q) {
        return base_bonus + 300;
    }
    if name.contains(q) {
        return base_bonus + 200;
    }
    if path.to_ascii_lowercase().contains(q) {
        return base_bonus + 80;
    }
    -1
}
