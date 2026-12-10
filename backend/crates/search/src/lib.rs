//! 工作区搜索的薄入口。
//!
//! 文件选择、编码检测、二进制判定、扩展名策略、目录身份、正则编译
//! 与遍历剪枝全部集中在 [`selection`] 这道深 seam；本模块只负责
//! 收集匹配并按上限截断。替换侧调用同一道 seam，因此搜索 / 预览 /
//! 替换永远看到同一份文件集合。

pub mod preview;
pub mod replace;
pub(crate) mod selection;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub use preview::{get_search_preview, get_file_preview, SearchPreview};
pub use replace::{
    preview_replace, replace_in_files, replace_single, ReplacePreview, ReplaceRange,
    ReplaceResult, ReplaceSummary,
};

// 供同 crate 的调用方与测试继续使用原有名字；实现只在 selection。
pub(crate) use selection::{build_pattern, compile_search_regex, read_file_content};

#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Regex error: {0}")]
    Regex(#[from] regex::Error),
    #[error("Search error: {0}")]
    Search(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub max_depth: Option<usize>,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            whole_word: false,
            use_regex: true,
            max_depth: Some(10),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchMatch {
    pub file: String,
    pub line_number: u64,
    /// 匹配在 `content` 中起始的字节偏移（UTF-8 字节，
    /// *不是*字符数——JS 使用 UTF-16 索引，换算由渲染器负责）。
    pub column: usize,
    /// 匹配的字节长度。前端需要它来高亮长度与查询字符串不同的
    /// 正则匹配（并正确切片中日韩内容）。
    #[serde(default)]
    pub match_length: usize,
    pub content: String,
}

/// 单次工作区搜索返回的匹配数上限。超过后提前停止收集
/// （`truncated` 置位，`total_matches` 为截断值，表示「还有更多」），
/// 避免超大工作区 + 高频词时内存与 IPC 序列化无限膨胀。
pub const MAX_MATCHES: usize = 5000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub matches: Vec<SearchMatch>,
    pub total_files: usize,
    pub total_matches: usize,
    /// 匹配数达到 `MAX_MATCHES` 上限而截断时为 true
    /// （`total_matches` / `total_files` 此时是下界）。
    #[serde(default)]
    pub truncated: bool,
}

/// 在目录中的所有 Markdown 与文本文件中搜索文本。
pub fn search_workspace(
    root_path: &Path,
    query: &str,
    options: &SearchOptions,
) -> Result<SearchResult, Error> {
    let pattern = build_pattern(query, options)?;
    let regex = compile_search_regex(&pattern, !options.case_sensitive)?;

    let mut matches = Vec::new();
    let mut files_with_matches = std::collections::HashSet::new();
    let mut truncated = false;

    'walk: for path in selection::walk_files(root_path, options.max_depth.unwrap_or(10)) {
        let file_path = path.to_string_lossy().to_string();

        // `find_iter` 报告行内**每一处**匹配；达到上限即截断。
        if let Ok(content) = read_file_content(&path) {
            for (line_number, line) in content.lines().enumerate() {
                for m in regex.find_iter(line) {
                    if matches.len() >= MAX_MATCHES {
                        truncated = true;
                        break 'walk;
                    }
                    files_with_matches.insert(file_path.clone());
                    matches.push(SearchMatch {
                        file: file_path.clone(),
                        line_number: (line_number + 1) as u64,
                        column: m.start(),
                        match_length: m.end().saturating_sub(m.start()),
                        content: line.to_string(),
                    });
                }
            }
        }
    }

    let total_matches = matches.len();
    Ok(SearchResult {
        matches,
        total_files: files_with_matches.len(),
        total_matches,
        truncated,
    })
}

/// 多根变体：对每个根各跑一次 `search_workspace` 并合并结果。
/// 匹配顺序按根保持（按 `root_paths` 给出的顺序）；每个根内部
/// 按遍历顺序排列。`total_files` 是所有根去重后的计数。
///
/// 空或不存在的根路径会被静默跳过——调用方本应已做校验，
/// 但部分配置失效（例如外接硬盘被卸载）不应让搜索崩溃。
pub fn search_workspace_multi(
    root_paths: &[&PathBuf],
    query: &str,
    options: &SearchOptions,
) -> Result<SearchResult, Error> {
    let mut all_matches: Vec<SearchMatch> = Vec::new();
    let mut files_with_matches: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    let mut truncated = false;
    for root in root_paths {
        if !root.exists() {
            continue;
        }
        let result = search_workspace(root, query, options)?;
        truncated = truncated || result.truncated;
        files_with_matches.extend(result.matches.iter().map(|m| m.file.clone()));
        all_matches.extend(result.matches);
        // 全局上限：跨根合并后同样不得无限增长。
        if all_matches.len() >= MAX_MATCHES {
            all_matches.truncate(MAX_MATCHES);
            truncated = true;
            break;
        }
    }

    let total_matches = all_matches.len();
    Ok(SearchResult {
        matches: all_matches,
        total_files: files_with_matches.len(),
        total_matches,
        truncated,
    })
}

/// 在单个文件中快速搜索。单文件入口不做工作区文件选择。
pub fn search_file(
    file_path: &PathBuf,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SearchMatch>, Error> {
    let pattern = build_pattern(query, options)?;
    let regex = compile_search_regex(&pattern, !options.case_sensitive)?;

    let mut matches = Vec::new();
    let file_path_str = file_path.to_string_lossy().to_string();

    let content = read_file_content(file_path)?;

    for (line_number, line) in content.lines().enumerate() {
        for m in regex.find_iter(line) {
            matches.push(SearchMatch {
                file: file_path_str.clone(),
                line_number: (line_number + 1) as u64,
                column: m.start(),
                match_length: m.end().saturating_sub(m.start()),
                content: line.to_string(),
            });
        }
    }

    Ok(matches)
}

#[cfg(test)]
mod tests;
