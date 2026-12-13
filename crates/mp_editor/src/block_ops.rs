//! 块级 Markdown 编辑原语：块模板插入、块上下移动、表格操作、图片属性编辑与图片粘贴落盘。

use crate::session::TabSession;
use assets::{ImagePasteMode, image_to_base64, save_pasted_image};
use markdown::ast::{ImageAlign, parse_image_attrs};
use markdown::TableOpType;
use mt_core::selection::Selection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockTemplate {
    CodeBlock,
    MathBlock,
    Mermaid,
    PlantUml,
    Table3x3,
    Frontmatter,
    Toc,
    HorizontalRule,
    FoldDetails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDir {
    Up,
    Down,
}

/// 在光标处插入结构化 Markdown 块模板。
pub fn insert_block_template(tab: &mut TabSession, tpl: BlockTemplate, ts_ms: u64) {
    let head = tab.selection.primary_position().unwrap_or(0);
    let (snippet, cursor_offset) = match tpl {
        BlockTemplate::CodeBlock => ("```rust\n\n```", 8),
        BlockTemplate::MathBlock => ("$$\n\n$$", 3),
        BlockTemplate::Mermaid => ("```mermaid\nflowchart TD\n  A[Start] --> B[End]\n```", 11),
        BlockTemplate::PlantUml => ("```plantuml\n@startuml\n  Alice -> Bob: Hello\n@enduml\n```", 12),
        BlockTemplate::Table3x3 => ("| Col 1 | Col 2 | Col 3 |\n| --- | --- | --- |\n|  |  |  |", 2),
        BlockTemplate::Frontmatter => ("---\ntitle: Document\n---\n\n", 11),
        BlockTemplate::Toc => ("[TOC]\n", 6),
        BlockTemplate::HorizontalRule => ("\n---\n\n", 6),
        BlockTemplate::FoldDetails => ("<details>\n<summary>Details</summary>\n\n\n\n</details>", 19),
    };
    let line = tab.document.char_to_line(head);
    let line_start = tab.document.line_to_char(line);
    let need_nl = head > line_start;
    // 光标后面同一行还有文字：块必须整块占满自己的行，后面的文字另起一行接在
    // 块后面。回归：在段落中间 `/code`、`/table`，后面的文字粘到代码块的收尾
    // 围栏、表格最后一行上（```后续文字、`|  |  |  |后续文字`），块被破坏。
    let rest = tab.document.line_text(line).trim_end_matches(['\r', '\n']).chars().count().saturating_sub(head - line_start);
    let split_after = rest > 0 && !snippet.ends_with('\n');
    let mut full = String::new();
    if need_nl {
        full.push('\n');
    }
    full.push_str(snippet);
    if split_after {
        full.push('\n');
    }
    tab.document.insert(head, &full);
    let shift = usize::from(need_nl);
    tab.selection = Selection::single(head + shift + cursor_offset);
    tab.commit_snapshot(ts_ms);
}

/// 上下移动包含主光标的顶层 Markdown 块（`Alt+Up`/`Alt+Down` 与拖拽手柄共用）。
pub fn move_active_block(tab: &mut TabSession, dir: MoveDir, ts_ms: u64) -> bool {
    let head_char = tab.selection.primary_position().unwrap_or(0);
    let head_byte = tab.document.char_to_byte(head_char);
    tab.ensure_parsed();
    if tab.parsed.ranges.len() < 2 {
        return false;
    }
    let Some(idx) = tab
        .parsed
        .ranges
        .iter()
        .position(|r| head_byte >= r.start && head_byte <= r.end)
    else {
        return false;
    };
    let (first_idx, second_idx) = match dir {
        MoveDir::Up if idx > 0 => (idx - 1, idx),
        MoveDir::Down if idx + 1 < tab.parsed.ranges.len() => (idx, idx + 1),
        _ => return false,
    };
    let r1 = &tab.parsed.ranges[first_idx];
    let r2 = &tab.parsed.ranges[second_idx];
    let text = tab.document.text_normalized();
    let s1 = text.get(r1.clone()).unwrap_or("").trim_end_matches('\n');
    let gap = text.get(r1.end..r2.start).unwrap_or("\n\n");
    let s2 = text.get(r2.clone()).unwrap_or("").trim_end_matches('\n');
    let rel = if idx == second_idx {
        head_byte.saturating_sub(r2.start)
    } else {
        head_byte.saturating_sub(r1.start)
    };
    let replacement = format!("{s2}{gap}{s1}");
    let c_start = tab.document.byte_to_char(r1.start);
    let c_end = tab.document.byte_to_char(r2.end);
    tab.document.replace(c_start, c_end, &replacement);
    let new_caret_byte = if dir == MoveDir::Up {
        r1.start + rel.min(s2.len())
    } else {
        r1.start + s2.len() + gap.len() + rel.min(s1.len())
    };
    let new_caret = tab.document.byte_to_char(new_caret_byte);
    tab.selection = Selection::single(new_caret);
    tab.commit_snapshot(ts_ms);
    true
}

/// 在给定字节范围的表格上执行行/列/对齐操作。只改文本，不挪光标；表格工具栏
/// 走 [`crate::table_cells::apply_table_tool`]。
pub fn apply_table_op(
    tab: &mut TabSession,
    table_range: std::ops::Range<usize>,
    op: &TableOpType,
    ts_ms: u64,
) -> bool {
    let applied = crate::table_cells::table_op(tab, table_range, op).is_some();
    if applied {
        tab.commit_snapshot(ts_ms);
    }
    applied
}

/// 更新或删除 Markdown 图片语法属性（支持 `{width=.. align=..}`）。
pub fn update_image_attrs(
    tab: &mut TabSession,
    img_range: std::ops::Range<usize>,
    width: Option<f32>,
    align: ImageAlign,
    delete: bool,
    ts_ms: u64,
) -> bool {
    let c0 = tab.document.byte_to_char(img_range.start);
    let mut c1 = tab.document.byte_to_char(img_range.end);
    let full = tab.document.text_normalized();
    let after = full.get(img_range.end..).unwrap_or("");
    let (_, _, used) = parse_image_attrs(after);
    if used > 0 {
        c1 = tab.document.byte_to_char(img_range.end + used);
    }
    if delete {
        tab.document.remove(c0, c1);
        tab.selection = Selection::single(c0);
        tab.commit_snapshot(ts_ms);
        return true;
    }
    let raw_img = tab.document.rope().slice(c0..tab.document.byte_to_char(img_range.end)).to_string();
    let mut attrs = Vec::new();
    if let Some(w) = width {
        attrs.push(format!("width={}", w.round() as u32));
    }
    match align {
        ImageAlign::Left => attrs.push("align=left".into()),
        ImageAlign::Center => attrs.push("align=center".into()),
        ImageAlign::Right => attrs.push("align=right".into()),
        ImageAlign::Inline => {}
    }
    let attr_str = if attrs.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", attrs.join(" "))
    };
    tab.document.replace(c0, c1, &format!("{raw_img}{attr_str}"));
    tab.commit_snapshot(ts_ms);
    true
}

/// 把剪贴板/拖放的 base64 图片保存至工作区 `.assets/images/` 或转成 Base64 并插入光标位置。
pub fn insert_pasted_image(
    tab: &mut TabSession,
    workspace_root: Option<&str>,
    base64_data: &str,
    original_name: Option<&str>,
    mode: ImagePasteMode,
    ts_ms: u64,
) -> Result<String, String> {
    let url = match (mode, workspace_root) {
        (ImagePasteMode::Local, Some(root)) => {
            let saved = save_pasted_image(root, base64_data, original_name).map_err(|e| e.to_string())?;
            saved.relative_path
        }
        _ => image_to_base64(base64_data).map_err(|e| e.to_string())?,
    };
    let head = tab.selection.primary_position().unwrap_or(0);
    let md = format!("![]({url})");
    tab.document.insert(head, &md);
    tab.selection = Selection::single(head + md.chars().count());
    tab.commit_snapshot(ts_ms);
    Ok(url)
}
