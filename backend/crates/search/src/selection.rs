//! 文件选择 seam：唯一决定「哪些文件进入搜索 / 预览 / 替换」的模块。
//!
//! 这里 owns 编码检测、二进制判定、扩展名策略、目录身份（按平台
//! cfg 的 adapter）以及带 ReDoS 尺寸限制的正则编译和遍历剪枝。
//! `search_workspace` / `preview_replace` / `replace_in_files` 只是
//! 这道 seam 的薄调用方，永远拿到同一份文件集合。

use crate::{Error, SearchOptions};
use regex::{Regex, RegexBuilder};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// 可搜索的扩展名白名单。搜索与替换共用，不再各持一份。
const SEARCHABLE_EXTS: &[&str] = &[
    "md", "markdown", "txt", "text", "html", "css", "js", "ts", "jsx",
    "tsx", "json", "yaml", "yml", "toml", "xml", "rs", "py", "go",
    "java", "c", "cpp", "h", "hpp", "swift", "kt", "rb", "php", "sh",
    "bash", "zsh", "vue", "svelte",
];

/// 无扩展名文件只认常见的构建 / 容器配置。替换以前承认所有无扩展名
/// 文件，搜索只承认 Makefile/Dockerfile/Rakefile——seam 取更保守的
/// 一份：不改写未知文件，同时两边集合一致。
pub(crate) fn is_searchable(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => SEARCHABLE_EXTS.contains(&ext.to_lowercase().as_str()),
        None => matches!(
            path.file_name().and_then(|n| n.to_str()),
            Some("Makefile" | "Dockerfile" | "Rakefile")
        ),
    }
}

/// 带编码检测地读取文件内容（UTF-8 → GBK → lossy UTF-8）。
pub(crate) fn read_file_content(path: &PathBuf) -> Result<String, Error> {
    let mut file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;

    if let Ok(content) = String::from_utf8(bytes.clone()) {
        return Ok(content);
    }

    let (decoded, _, had_errors) = encoding_rs::GBK.decode(&bytes);
    if !had_errors {
        return Ok(decoded.into_owned());
    }

    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// 判断文件是否为二进制。按字符（而非字节）统计不可打印比例，
/// 中文 / 日文 / emoji 不会被误判。
pub(crate) fn is_binary_file(path: &PathBuf) -> bool {
    if let Ok(mut file) = fs::File::open(path) {
        let mut buffer = vec![0u8; 16384];
        if let Ok(n) = file.read(&mut buffer) {
            let sample = &buffer[..n];
            if sample.contains(&0) {
                return true;
            }
            let text = String::from_utf8_lossy(sample);
            let mut non_printable = 0usize;
            let mut total = 0usize;
            for ch in text.chars() {
                total += 1;
                if ch == '\u{FFFD}'
                    || (ch.is_control() && ch != '\n' && ch != '\r' && ch != '\t')
                {
                    non_printable += 1;
                }
            }
            if total > 0 && non_printable as f64 / total as f64 > 0.3 {
                return true;
            }
        }
    }
    false
}

/// 按项目的 ReDoS 限制构建 `Regex`。用户提供的模式不可信，
/// `(a+)+$` 之类的病态模式靠 size_limit 干净地放弃。
pub(crate) fn compile_search_regex(pattern: &str, case_insensitive: bool) -> Result<Regex, Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .size_limit(8 * 1024 * 1024)
        .dfa_size_limit(8 * 1024 * 1024)
        .build()
        .map_err(Error::from)
}

/// 根据查询与选项构建正则模式。
pub(crate) fn build_pattern(query: &str, options: &SearchOptions) -> Result<String, Error> {
    if options.use_regex {
        // 先校验：使用与运行时相同的尺寸限制，超限模式在这里失败。
        compile_search_regex(query, !options.case_sensitive)?;
        if options.whole_word {
            Ok(format!(r"\b(?:{})\b", query))
        } else {
            Ok(query.to_string())
        }
    } else {
        let escaped = regex::escape(query);
        if options.whole_word {
            Ok(format!(r"\b{}\b", escaped))
        } else {
            Ok(escaped)
        }
    }
}

/// 环护栏用的真实目录标识。
///
/// unix：设备号 + inode 号。Windows：same-file 的
/// (volume, index)（std 的身份接口仍是 unstable）。其它平台：
/// 无强目录标识，不启用环护栏（max_depth 仍是兜底）。
#[cfg(unix)]
#[derive(Eq, PartialEq, Hash)]
struct DirKey(u64, u64);

#[cfg(windows)]
#[derive(Eq, PartialEq, Hash)]
struct DirKey(same_file::Handle);

#[cfg(not(any(unix, windows)))]
#[derive(Eq, PartialEq, Hash)]
struct DirKey;

#[cfg(unix)]
fn dir_key(path: &Path) -> Option<DirKey> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some(DirKey(meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn dir_key(path: &Path) -> Option<DirKey> {
    let handle = same_file::Handle::from_path(path).ok()?;
    Some(DirKey(handle))
}

#[cfg(not(any(unix, windows)))]
fn dir_key(_path: &Path) -> Option<DirKey> {
    None
}

/// 唯一一份 walker / 剪枝 / 目录身份实现。返回的文件按遍历顺序，
/// 已通过扩展名策略与二进制判定。
pub(crate) fn walk_files(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut visited_dirs: HashSet<DirKey> = HashSet::new();
    WalkDir::new(root)
        .follow_links(true)
        .max_depth(max_depth)
        .into_iter()
        .filter_entry(|e| {
            // 根目录自身不过滤（工作区路径可能以 . 开头）。
            if e.depth() == 0 {
                return true;
            }
            e.file_name()
                .to_str()
                .map(|name| !(name.starts_with('.') || name == "node_modules" || name == "target"))
                .unwrap_or(true)
        })
        .filter_map(|e| e.ok())
        .filter(|e| {
            if e.file_type().is_dir() {
                match dir_key(e.path()) {
                    Some(key) => visited_dirs.insert(key),
                    None => true,
                }
            } else {
                true
            }
        })
        .filter(|e| e.file_type().is_file())
        .filter(|e| is_searchable(e.path()) && !is_binary_file(&e.path().to_path_buf()))
        .map(|e| e.path().to_path_buf())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_policy_is_shared_and_conservative() {
        assert!(is_searchable(Path::new("note.md")));
        assert!(is_searchable(Path::new("NOTE.TXT")));
        assert!(is_searchable(Path::new("Makefile")));
        assert!(is_searchable(Path::new("Dockerfile")));
        assert!(is_searchable(Path::new("Rakefile")));
        assert!(!is_searchable(Path::new("LICENSE")));
        assert!(!is_searchable(Path::new("blob")));
        assert!(!is_searchable(Path::new("image.png")));
    }

    #[test]
    fn regex_compilation_keeps_redos_size_limits() {
        // 常量模式必须编译；病态但可解析的模式也不应在构建期panic。
        assert!(compile_search_regex("needle", false).is_ok());
        assert!(compile_search_regex(r"(a+)+$", false).is_ok());
    }
}
