//! 差分层对比测试：旧实现（f5ebf3f）生成的 `goldens/goldens.json`
//! 对比当前实现同名函数的输出。
//!
//! - 没有 golden 文件时跳过（首次需显式跑 `scripts/differential-goldens.sh`）。
//! - 差异命中 `APPROVED-DIFFERENCES.md`（每行 `key*` 前缀匹配）视为有意变更，跳过。
//! - 其余差异即回归，逐条打印并失败。

use std::path::PathBuf;

const GOLDENS: &str = "backend/crates/markdown/tests/goldens/goldens.json";
const APPROVED: &str = "backend/crates/markdown/tests/goldens/APPROVED-DIFFERENCES.md";

fn approved_prefixes() -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(APPROVED) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_end_matches('*').to_string())
        .collect()
}

fn is_approved(key: &str, approved: &[String]) -> bool {
    approved.iter().any(|p| key.starts_with(p))
}

/// 生成一个 JSON map：key → 当前实现对该语料的输出（与 dumper 相同的面）。
fn current_outputs() -> std::collections::BTreeMap<String, String> {
    use std::collections::BTreeMap;
    let corpus = "backend/crates/markdown/tests/corpus";
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(corpus) else {
        return out;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "md").unwrap_or(false))
        .collect();
    files.sort();
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap_or_default();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();

        out.insert(
            format!("{name}:to_html"),
            markdown::render::to_html_with_diagrams_and_footnotes(&src),
        );
        out.insert(
            format!("{name}:headings"),
            markdown::extract_headings(&src)
                .iter()
                .map(|(lvl, text)| format!("{lvl}:{text}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        out.insert(
            format!("{name}:wikilinks"),
            markdown::extract_wikilinks(&src)
                .iter()
                .map(|l| l.page.clone())
                .collect::<Vec<_>>()
                .join("\n"),
        );
        out.insert(
            format!("{name}:tags"),
            markdown::extract_tags(&src)
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    out
}

#[test]
fn differential_goldens_match_current() {
    let goldens_path = PathBuf::from(GOLDENS);
    if !goldens_path.exists() {
        eprintln!("⚠ 没有 {} —— 跳过差分层（先跑 scripts/differential-goldens.sh 生成）", GOLDENS);
        return;
    }
    let goldens: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(&goldens_path).expect("read goldens"))
            .expect("goldens.json is a map");

    let approved = approved_prefixes();
    let current = current_outputs();
    let mut diffs = Vec::new();

    // golden 里每条都要在当前实现里存在且一致（除非批准）。
    for (key, old_value) in &goldens {
        if is_approved(key, &approved) {
            continue;
        }
        let some = current.get(key);
        match some {
            Some(new_value) if new_value == &old_value.as_str().unwrap_or_default() => {}
            Some(new_value) => diffs.push(format!(
                "{key}:\n  旧: {}\n  新: {}",
                old_value.as_str().unwrap_or_default().chars().take(400).collect::<String>(),
                new_value.chars().take(400).collect::<String>(),
            )),
            None => diffs.push(format!("{key}: 当前实现没有这个输出面")),
        }
    }

    if !diffs.is_empty() {
        panic!(
            "{} 处差异（有意变更请记录到 {APPROVED}）:\n\n{}",
            diffs.len(),
            diffs.join("\n\n")
        );
    }
    // 反向：当前拥有而 golden 没有的面，说明 corpus 或 dumper 与测试漂移了。
    for key in current.keys() {
        if !goldens.contains_key(key) && !is_approved(key, &approved) {
            eprintln!("ℹ {key} 在 golden 中缺失（corpus/dumper 与测试不同步）——未断言");
        }
    }
    eprintln!("✅ 差分层通过：{} 条输出与旧实现一致", goldens.len());
}