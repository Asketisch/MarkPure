use super::*;

#[test]
fn test_strip_footnote_refs_consumes_label() {
    // 回归：旧的 `i += close + 1` 少跳 2 字节，label 残留
    //（"see [^a] now" → "see [1]a] now"）。
    let footnotes = vec![markdown::FootnoteDef {
        label: "a".to_string(),
        content: "note text".to_string(),
        number: 1,
    }];
    let out = strip_footnote_refs("see [^a] now", &footnotes);
    assert_eq!(out, "see [1] now");
}

#[test]
fn export_word_basic_heading_and_paragraph() {
    let md = "# Title\n\nHello world.\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    // 输出必须是有效的 zip（docx 文件就是 zip）。
    assert!(bytes.len() > 4, "output too small");
    // PK\x03\x04 是 zip 文件头的魔数。
    assert_eq!(
        &bytes[0..4],
        b"PK\x03\x04",
        "docx is not a valid zip archive"
    );
}

#[test]
fn export_word_contains_title() {
    let md = "# Hello\n\nbody\n";
    let bytes = export_word(md, "My Title").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    assert!(s.contains("My Title"), "title missing from docx");
    assert!(s.contains("Hello"), "heading missing from docx");
    assert!(s.contains("body"), "paragraph missing from docx");
}

#[test]
fn export_word_handles_no_mermaid() {
    // 不含 mermaid 的纯 Markdown 仍应生成有效的 docx，且不嵌入 PNG。
    let md = "## Subtitle\n\nSome **bold** text.\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    // 无 mermaid 块时不应出现 word/media/ 目录。docx-rs 仅在
    // 添加 Pic 时才会创建 media 目录。
    assert!(!s.contains("word/media/"), "unexpected media folder");
}

#[test]
fn export_word_ordered_list_preserves_real_numbers() {
    let md = "# T\n\n5. first\n6. second\n10. tenth\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes).to_string();
    assert!(s.contains("5. first"), "expected '5. first' in docx");
    assert!(s.contains("10. tenth"), "expected '10. tenth' in docx");
    let md2 = "# T\n\npi is 3.14 approx\n";
    let bytes2 = export_word(md2, "T").expect("should produce bytes");
    let s2 = String::from_utf8_lossy(&bytes2).to_string();
    assert!(s2.contains("pi is 3.14 approx"), "decimal text mangled: {s2}");
}

#[test]
fn export_word_inline_footnote_refs_are_renumbered_not_leaked() {
    let md = "Body with a ref [^a] and text.\n\n[^a]: The definition.\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes).to_string();
    assert!(s.contains("[1]"), "renumbered ref missing: {s}");
    assert!(!s.contains("[^a]"), "raw footnote marker leaked into docx");
    assert!(s.contains("The definition"), "footnote section missing");
}

#[test]
fn strip_footnote_refs_keeps_unknown_labels_intact() {
    let notes: Vec<Footnote> = Vec::new();
    assert_eq!(
        strip_footnote_refs("see [^missing] here", &notes),
        "see [^missing] here"
    );
    assert_eq!(strip_footnote_refs("a [^ b", &notes), "a [^ b");
    assert_eq!(strip_footnote_refs("你好 [^x] 世界", &notes), "你好 [^x] 世界");
}

#[test]
fn export_word_mermaid_block_uses_fallback_when_mmdc_missing() {
    let _guard = crate::render::backend_guard(crate::render::Backend::Unavailable);
    // 注入不可用后端，强制测试回退文本路径。
    let md = "before\n\n```mermaid\ngraph TD\n    A --> B\n```\n\nafter\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    assert!(
        s.contains("Mermaid diagram unavailable"),
        "fallback message missing: {}",
        &s[..s.len().min(2000)]
    );
}

#[test]
fn export_word_mermaid_embeds_pure_rust_png() {
    let _guard = crate::render::backend_guard(crate::render::Backend::PureRust);
    // 注入纯 Rust 后端，Mermaid 应渲染并嵌入 word/media/。
    let md = "before\n\n```mermaid\nflowchart LR\n    A[Start] --> B[End]\n```\n\nafter\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    assert!(
        s.contains("word/media/"),
        "expected pure-Rust Mermaid PNG inside word/media/"
    );
}

#[test]
fn export_word_table_becomes_a_real_table() {
    let md = "| 列 A | 列 B |\n| --- | --- |\n| 值 1 | 值 2 |\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    assert!(s.contains("<w:tbl>"), "no table in output");
    assert!(s.contains("列 A") && s.contains("值 2"), "cell text missing");
    assert_eq!(s.matches("<w:tr>").count(), 2, "unexpected row count");
}

#[test]
fn export_word_table_keeps_escaped_pipe_in_cell() {
    let md = "| 表头 |\n| --- |\n| a\\|b |\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    assert_eq!(s.matches("<w:tr>").count(), 2, "escaped pipe split the row");
    assert!(s.contains("a|b"), "escaped pipe lost");
}

#[test]
fn export_word_table_followed_by_heading_keeps_order() {
    let md = "| A |\n| --- |\n| 1 |\n\n## 之后的标题\n";
    let bytes = export_word(md, "T").expect("should produce bytes");
    let s = String::from_utf8_lossy(&bytes);
    let tbl = s.find("<w:tbl>").expect("no table");
    let heading = s.find("Heading2").expect("no heading");
    assert!(tbl < heading, "heading must come after the table");
}
