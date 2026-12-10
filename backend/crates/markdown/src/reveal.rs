//! 光标邻近语法揭示（Instant Reveal）的薄 adapter。
//!
//! 语法选项、事件流、builder 与 SourceMap 全部由 AST 解析 seam
//! 拥有；本模块只把光标附近的叶子块请求翻译为一次
//! `parse_document_with_caret`，并在必要时给出逐字回退。

use crate::ast::{parse_document_with_caret, verbatim_inline, MdBlock};

/// 对活动段落或标题块执行光标邻近语法展开。
///
/// 光标未触及行内语法时返回普通 AST 块；进入或紧邻语法区间时，
/// 返回的块带 `marker: true` 的 run 与精确 SourceMap 偏移，使光标
/// 移动、删除与输入法组字直接作用于 Markdown 原文。
pub fn reveal_leaf_block(
    leaf_src: &str,
    caret_rel_byte: Option<usize>,
    ime_preedit: Option<&str>,
    soft_breaks: bool,
) -> MdBlock {
    let trimmed = leaf_src.trim_end_matches(['\r', '\n']);
    let doc = parse_document_with_caret(trimmed, soft_breaks, caret_rel_byte, ime_preedit);
    match doc.blocks.into_iter().next() {
        Some(block @ (MdBlock::Paragraph(_) | MdBlock::Heading { .. })) => block,
        // 非段落 / 标题叶子块逐字展示，保持既有契约。
        _ => MdBlock::Paragraph(verbatim_inline(trimmed, caret_rel_byte, ime_preedit)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveals_markers_only_near_caret_and_maps_preedit() {
        let raw = "Hello **world**!";
        let hidden = reveal_leaf_block(raw, Some(0), None, false);
        let MdBlock::Paragraph(c) = hidden else { panic!("expected paragraph") };
        assert!(!c.runs.iter().any(|r| r.style.marker));

        let revealed = reveal_leaf_block(raw, Some(8), Some("中文"), false);
        let MdBlock::Paragraph(c2) = revealed else { panic!("expected paragraph") };
        assert!(c2.runs.iter().any(|r| r.style.marker));
        assert!(c2.runs.iter().any(|r| r.style.preedit));
        assert!(c2.text.contains("中文"));
    }

    #[test]
    fn reveal_heading_prefix_and_keeps_text_mapped_to_source() {
        let MdBlock::Heading { level, content, .. } =
            reveal_leaf_block("# Title", Some(0), None, false)
        else {
            panic!("expected heading")
        };
        assert_eq!(level, 1);
        assert!(content.runs.iter().any(|r| r.style.marker));
        assert_eq!(content.text, "# Title");
        assert!(content.map.source_of(0).is_some());
    }
}
