//! 差分层 oracle dumper：在旧 worktree（f5ebf3f）里以相同的语料
//! 输出 `to_html` / `export_html` / `extract_headings` 等的结果，
//! 供新的实现逐项对比。
//!
//! 通过 `scripts/differential-goldens.sh` 调用；不参与主仓构建。

use std::collections::BTreeMap;
use std::path::PathBuf;

fn main() {
    // 语料目录：默认从仓库根的相对路径定位（脚本在 worktree/scripts/oracle 里运行）。
    let corpus = PathBuf::from("../../backend/crates/markdown/tests/corpus");
    let mut entries = BTreeMap::new();

    let mut md_files: Vec<_> = std::fs::read_dir(&corpus)
        .expect("corpus dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "md").unwrap_or(false))
        .collect();
    md_files.sort();

    for path in md_files {
        let src = std::fs::read_to_string(&path).expect("read corpus file");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();

        let html = markdown::render::to_html_with_diagrams_and_footnotes(&src);
        entries.insert(format!("{name}:to_html"), html);

        let headings: Vec<String> = markdown::extract_headings(&src)
            .iter()
            .map(|(lvl, text)| format!("{lvl}:{text}"))
            .collect();
        entries.insert(format!("{name}:headings"), headings.join("\n"));

        let links: Vec<String> = markdown::extract_wikilinks(&src)
            .iter()
            .map(|l| l.target.clone())
            .collect();
        entries.insert(format!("{name}:wikilinks"), links.join("\n"));

        let tags: Vec<String> = markdown::extract_tags(&src)
            .iter()
            .map(|t| t.name.clone())
            .collect();
        entries.insert(format!("{name}:tags"), tags.join("\n"));

        let export_html = export::export_html(&src, &name, None);
        entries.insert(format!("{name}:export_html"), export_html);
    }

    println!("{}", serde_json::to_string_pretty(&entries).expect("serialize"));
}