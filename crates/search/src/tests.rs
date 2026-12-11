use super::*;
use crate::selection::is_binary_file;

#[test]
fn test_search_options_default() {
    let options = SearchOptions::default();
    assert!(!options.case_sensitive);
    assert!(options.use_regex);
}

#[test]
fn test_build_pattern_literal() {
    let options = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        max_depth: Some(10),
    };
    let pattern = build_pattern("hello world", &options).unwrap();
    // 空格不是正则特殊字符，因此无需转义
    assert_eq!(pattern, "hello world");
}

#[test]
fn test_build_pattern_whole_word() {
    let options = SearchOptions {
        case_sensitive: false,
        whole_word: true,
        use_regex: false,
        max_depth: Some(10),
    };
    let pattern = build_pattern("hello", &options).unwrap();
    assert_eq!(pattern, r"\bhello\b");
}

#[test]
fn search_file_reports_every_match_on_a_line() {
    // 一行内多处匹配必须逐处报告（旧实现每行只报第一处）。
    let dir = std::env::temp_dir().join(format!("markpure-search-multi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("multi.md");
    std::fs::write(&f, "cat cat cat\nnope\ncat\n").unwrap();
    let options = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        max_depth: Some(10),
    };
    let matches = search_file(&f, "cat", &options).unwrap();
    assert_eq!(matches.len(), 4, "expected 4 matches, got {:?}", matches);
    let cols: Vec<usize> = matches.iter().map(|m| m.column).collect();
    assert_eq!(cols, vec![0, 4, 8, 0]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_workspace_caps_matches() {
    // 高频词 + 大文件不得产生无上限的结果集。
    let dir = std::env::temp_dir().join(format!("markpure-search-cap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let body: String = (0..6000).map(|i| format!("needle-{i}")).collect();
    std::fs::write(dir.join("big.md"), body).unwrap();
    let options = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        max_depth: Some(10),
    };
    let result = search_workspace(&dir, "needle", &options).unwrap();
    assert_eq!(result.matches.len(), MAX_MATCHES, "matches not capped");
    assert!(result.truncated, "truncated flag not set");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn search_workspace_survives_symlink_cycle() {
    // sub/loop -> 根目录 的符号链接环：环护栏必须剪枝，
    // 匹配只出现一次（无环护栏时文件会沿环重复出现）。
    let dir = std::env::temp_dir().join(format!("markpure-search-cycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("note.md"), "TODO cycle").unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("sub").join("loop")).unwrap();
    let options = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        max_depth: Some(100), // 故意给大深度：环只能靠护栏终止
    };
    let result = search_workspace(&dir, "TODO", &options).unwrap();
    assert_eq!(
        result.matches.len(),
        1,
        "symlink cycle caused duplicate matches: {:?}",
        result.matches
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 多根搜索：跨两个临时目录搜索并确认两个根的匹配都返回了。
/// 临时目录名带 "root-a" / "root-b"，以便从结果中的文件路径
/// 观察到跨根合并的效果。
#[test]
fn search_workspace_multi_merges_across_roots() {
    let dir_a = std::env::temp_dir().join("markpure-search-root-a");
    let dir_b = std::env::temp_dir().join("markpure-search-root-b");
    let _ = std::fs::remove_dir_all(&dir_a);
    let _ = std::fs::remove_dir_all(&dir_b);
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    std::fs::write(dir_a.join("a-note.md"), "TODO here").unwrap();
    std::fs::write(dir_b.join("b-note.md"), "TODO here").unwrap();

    let options = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        max_depth: Some(10),
    };
    let result = search_workspace_multi(&[&dir_a, &dir_b], "TODO", &options).unwrap();
    assert!(result.total_matches >= 2);
    let has_a = result.matches.iter().any(|m| m.file.contains("root-a"));
    let has_b = result.matches.iter().any(|m| m.file.contains("root-b"));
    assert!(has_a, "missing matches from root-a: {:?}", result.matches);
    assert!(has_b, "missing matches from root-b: {:?}", result.matches);

    // 不存在的根被静默跳过，而不是报错。
    let bogus = std::path::PathBuf::from("/nonexistent/markpure-zzz");
    let result2 = search_workspace_multi(&[&dir_a, &bogus], "TODO", &options).unwrap();
    assert!(result2.total_matches >= 1);

    let _ = std::fs::remove_dir_all(&dir_a);
    let _ = std::fs::remove_dir_all(&dir_b);
}

/// 中文文件不能被判成二进制——否则工作区搜索完全搜不到中文内容。
#[test]
fn utf8_chinese_file_is_not_binary() {
    let dir = std::env::temp_dir().join(format!("markpure-search-cn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("中文.md");
    std::fs::write(&file, "# 标题\n\n这是一段中文正文，混着 english 单词。\n").unwrap();

    assert!(
        !is_binary_file(&file),
        "含中文的 Markdown 被误判成二进制文件"
    );

    let options = SearchOptions {
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        max_depth: Some(10),
    };
    let result = search_workspace(&dir, "中文正文", &options).unwrap();
    assert_eq!(result.total_matches, 1, "中文内容搜不到：{:?}", result);
    assert!(result.matches[0].file.ends_with("中文.md"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// 真正的二进制文件（含 NUL）仍然要判成二进制并跳过。
#[test]
fn binary_file_with_nul_is_still_detected() {
    let dir = std::env::temp_dir().join(format!("markpure-search-bin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("blob.md");
    let mut bytes = b"# header\n".to_vec();
    bytes.extend_from_slice(&[0u8, 1, 2, 3, 0, 255]);
    std::fs::write(&file, &bytes).unwrap();

    assert!(is_binary_file(&file), "含 NUL 的文件应判为二进制");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 搜索 / 预览 / 实际替换共用同一道文件选择 seam：三者命中的文件
/// 集合必须逐项相等。以前搜索只认 Makefile/Dockerfile/Rakefile，
/// 替换却承认所有无扩展名文件，集合会漂移。
#[test]
fn search_and_replace_select_the_same_file_set() {
    let dir = std::env::temp_dir().join(format!("markpure-search-seam-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("node_modules")).unwrap();
    std::fs::write(dir.join("note.md"), "needle\n").unwrap();
    std::fs::write(dir.join("raw.txt"), "needle\n").unwrap();
    std::fs::write(dir.join("Makefile"), "needle\n").unwrap();
    // seam 不选择：未知扩展名 / 不在白名单的无扩展名 / 隐藏 / 二进制。
    std::fs::write(dir.join("LICENSE"), "needle\n").unwrap();
    std::fs::write(dir.join("image.png"), "needle\n").unwrap();
    std::fs::write(dir.join(".hidden.md"), "needle\n").unwrap();
    std::fs::write(dir.join("node_modules").join("dep.md"), "needle\n").unwrap();
    std::fs::write(dir.join("blob.md"), [b'n', b'e', 0u8, b'd', b'l', b'e']).unwrap();

    let options = SearchOptions {
        case_sensitive: true,
        whole_word: false,
        use_regex: false,
        max_depth: Some(10),
    };

    let search: std::collections::BTreeSet<String> = search_workspace(&dir, "needle", &options)
        .unwrap()
        .matches
        .iter()
        .map(|m| m.file.clone())
        .collect();
    let preview: std::collections::BTreeSet<String> = preview_replace(&dir, "needle", "X", &options)
        .unwrap()
        .iter()
        .map(|p| p.file_path.clone())
        .collect();
    let replaced: std::collections::BTreeSet<String> = replace_in_files(&dir, "needle", "X", &options)
        .unwrap()
        .results
        .iter()
        .map(|r| r.file_path.clone())
        .collect();

    assert_eq!(search, preview, "search vs preview file set drifted");
    assert_eq!(search, replaced, "search vs replace file set drifted");
    assert_eq!(search.len(), 3, "expected note.md, raw.txt, Makefile");

    let _ = std::fs::remove_dir_all(&dir);
}
