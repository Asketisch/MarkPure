//! `/` 与 `@` 快捷插入面板、`[[` Wiki 链接建议、`#` 标签补全及代码片段加载与模板展开。

use crate::block_ops::{BlockTemplate, insert_block_template};
use crate::live_ops::{insert_inline_text, toggle_heading, toggle_line_prefix, LinePrefixKind};
use crate::session::TabSession;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickInsertItem {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
}

pub const QUICK_INSERT_ITEMS: &[QuickInsertItem] = &[
    QuickInsertItem { id: "paragraph", title: "Paragraph", subtitle: "Plain text paragraph", category: "Basic", icon: "¶" },
    QuickInsertItem { id: "hr", title: "Horizontal Rule", subtitle: "---", category: "Basic", icon: "—" },
    QuickInsertItem { id: "heading1", title: "Heading 1", subtitle: "# Heading", category: "Headings", icon: "H1" },
    QuickInsertItem { id: "heading2", title: "Heading 2", subtitle: "## Heading", category: "Headings", icon: "H2" },
    QuickInsertItem { id: "heading3", title: "Heading 3", subtitle: "### Heading", category: "Headings", icon: "H3" },
    QuickInsertItem { id: "heading4", title: "Heading 4", subtitle: "#### Heading", category: "Headings", icon: "H4" },
    QuickInsertItem { id: "heading5", title: "Heading 5", subtitle: "##### Heading", category: "Headings", icon: "H5" },
    QuickInsertItem { id: "heading6", title: "Heading 6", subtitle: "###### Heading", category: "Headings", icon: "H6" },
    QuickInsertItem { id: "codeblock", title: "Code Block", subtitle: "```language ... ```", category: "Advanced", icon: "{ }" },
    QuickInsertItem { id: "blockquote", title: "Blockquote", subtitle: "> Block quote", category: "Advanced", icon: "❝" },
    QuickInsertItem { id: "table", title: "Table", subtitle: "| Col | Col |", category: "Advanced", icon: "⊞" },
    QuickInsertItem { id: "mathblock", title: "Math Block", subtitle: "$$ ... $$", category: "Advanced", icon: "∑" },
    QuickInsertItem { id: "mermaid", title: "Mermaid Diagram", subtitle: "graph TD / flowchart", category: "Advanced", icon: "◇" },
    QuickInsertItem { id: "plantuml", title: "PlantUML Diagram", subtitle: "@startuml ... @enduml", category: "Advanced", icon: "◊" },
    QuickInsertItem { id: "toc", title: "Table of Contents", subtitle: "[TOC]", category: "Advanced", icon: "☰" },
    QuickInsertItem { id: "footnote_ref", title: "Footnote Reference", subtitle: "[^1]", category: "Advanced", icon: "¹" },
    QuickInsertItem { id: "bulletlist", title: "Bullet List", subtitle: "- List item", category: "Lists", icon: "•" },
    QuickInsertItem { id: "orderedlist", title: "Ordered List", subtitle: "1. List item", category: "Lists", icon: "1." },
    QuickInsertItem { id: "tasklist", title: "Task List", subtitle: "- [ ] Task item", category: "Lists", icon: "☐" },
    QuickInsertItem { id: "frontmatter", title: "Frontmatter", subtitle: "--- YAML ---", category: "Insert", icon: "⚙" },
];

pub fn search_quick_insert(query: &str) -> Vec<&'static QuickInsertItem> {
    if query.is_empty() {
        return QUICK_INSERT_ITEMS.iter().collect();
    }
    let q = query.to_ascii_lowercase();
    QUICK_INSERT_ITEMS
        .iter()
        .filter(|it| {
            it.title.to_ascii_lowercase().contains(&q)
                || it.id.contains(&q)
                || it.subtitle.to_ascii_lowercase().contains(&q)
                || it.category.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn apply_quick_insert(tab: &mut TabSession, item_id: &str, trigger_start_char: Option<usize>, ts_ms: u64) -> bool {
    let revision_before = tab.document.revision();
    if let Some(start) = trigger_start_char {
        let head = tab.selection.primary_position().unwrap_or(0);
        if start < head {
            tab.document.remove(start, head);
            tab.selection = mt_core::selection::Selection::single(start);
        }
    }
    match item_id {
        "paragraph" => toggle_heading(tab, 0, ts_ms),
        "hr" => insert_block_template(tab, BlockTemplate::HorizontalRule, ts_ms),
        "heading1" => toggle_heading(tab, 1, ts_ms),
        "heading2" => toggle_heading(tab, 2, ts_ms),
        "heading3" => toggle_heading(tab, 3, ts_ms),
        "heading4" => toggle_heading(tab, 4, ts_ms),
        "heading5" => toggle_heading(tab, 5, ts_ms),
        "heading6" => toggle_heading(tab, 6, ts_ms),
        "codeblock" => insert_block_template(tab, BlockTemplate::CodeBlock, ts_ms),
        "blockquote" => toggle_line_prefix(tab, LinePrefixKind::Blockquote, ts_ms),
        "table" => insert_block_template(tab, BlockTemplate::Table3x3, ts_ms),
        "mathblock" => insert_block_template(tab, BlockTemplate::MathBlock, ts_ms),
        "mermaid" => insert_block_template(tab, BlockTemplate::Mermaid, ts_ms),
        "plantuml" => insert_block_template(tab, BlockTemplate::PlantUml, ts_ms),
        "toc" => insert_block_template(tab, BlockTemplate::Toc, ts_ms),
        "footnote_ref" => insert_inline_text(tab, "[^1]", ts_ms),
        "bulletlist" => toggle_line_prefix(tab, LinePrefixKind::Bullet, ts_ms),
        "orderedlist" => toggle_line_prefix(tab, LinePrefixKind::Ordered, ts_ms),
        "tasklist" => toggle_line_prefix(tab, LinePrefixKind::Task, ts_ms),
        "frontmatter" => insert_block_template(tab, BlockTemplate::Frontmatter, ts_ms),
        _ => return false,
    }
    // 条目自己没有改动时（比如对普通段落执行「正文」），把删掉 `/查询` 这一步补记
    // 到撤销树：否则文档已经变了，撤销树与解析缓存还停在旧文本上。
    if tab.document.revision() != revision_before && tab.parsed.len_bytes != tab.document.len_bytes() {
        tab.commit_snapshot(ts_ms);
    }
    true
}

/// 把 `[start, 光标)` 里的触发字符与已输入的查询替换成 `[[target]]`，光标落到链接之后。
///
/// 输入 `[` 时自动配对会补一个 `]`（两个 `[` 就是两个），补全只替换到光标为止，
/// 那些 `]` 就留在链接后面。回归：`[[` + `tar` + 回车得到 `[[target]]]`。紧跟着光标的
/// 一串闭合 `]`（自动配对的，或用户自己敲的）一并吃掉——链接自带闭合括号。
pub fn complete_wikilink(tab: &mut TabSession, start: usize, target: &str, ts_ms: u64) {
    let head = tab
        .selection
        .primary_position()
        .unwrap_or(start)
        .clamp(start, tab.document.len_chars());
    let mut end = head;
    while tab.document.rope().get_char(end) == Some(']') {
        end += 1;
    }
    let link = format!("[[{target}]]");
    tab.document.replace(start, end, &link);
    tab.selection = mt_core::selection::Selection::single(start + link.chars().count());
    tab.commit_snapshot(ts_ms);
}

/// 从工作区文件路径集合生成 `[[` Wiki 链接候选（去重、按相关度排序）。
pub fn wikilink_candidates(file_paths: &[String], query: &str) -> Vec<(String, String)> {
    let q = query.to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for p in file_paths {
        let Some(stem) = Path::new(p).file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !q.is_empty() && !stem.to_ascii_lowercase().contains(&q) {
            continue;
        }
        if seen.insert(stem.to_string()) {
            results.push((stem.to_string(), p.clone()));
        }
    }
    results.sort_by(|a, b| a.0.cmp(&b.0));
    results
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub name: String,
    pub body: String,
    pub path: String,
}

/// 读取 `<config_dir>/snippets/*.md` 自定义模板；为空时提供常用默认模板。
pub fn load_snippets(config_dir: Option<&Path>) -> Vec<Snippet> {
    let mut out = Vec::new();
    if let Some(dir) = config_dir {
        let sdir = dir.join("snippets");
        if let Ok(rd) = std::fs::read_dir(&sdir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) == Some("md")
                    && let Ok(body) = std::fs::read_to_string(&p)
                {
                    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("snippet").to_string();
                    out.push(Snippet {
                        name,
                        body,
                        path: p.to_string_lossy().to_string(),
                    });
                }
            }
        }
    }
    if out.is_empty() {
        out.push(Snippet {
            name: "Daily Note".into(),
            body: "# {{date}}\n\n## Tasks\n\n- [ ] \n\n## Notes\n\n".into(),
            path: String::new(),
        });
        out.push(Snippet {
            name: "Meeting Log".into(),
            body: "## Meeting — {{date}} {{time}}\n\n- **Attendees**: \n- **Action Items**:\n  - [ ] \n".into(),
            path: String::new(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// 展开代码片段中的 `{{date}}`、`{{time}}`、`{{uuid}}` 占位符。
pub fn expand_snippet_template(raw: &str, now_unix_secs: u64) -> String {
    let days = now_unix_secs / 86_400;
    let (y, m, d) = unix_days_to_ymd(days);
    let secs_today = now_unix_secs % 86_400;
    let hh = secs_today / 3600;
    let mm = (secs_today % 3600) / 60;
    let date = format!("{y:04}-{m:02}-{d:02}");
    let time = format!("{hh:02}:{mm:02}");
    let uuid = format!(
        "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        (now_unix_secs as u32).wrapping_mul(2654435761),
        (now_unix_secs >> 16) as u16,
        (days as u16) & 0x0fff,
        (secs_today as u16) & 0x0fff,
        now_unix_secs.wrapping_mul(0x9E37_79B9_7F4A_7C15) & 0xFFFF_FFFF_FFFF
    );
    raw.replace("{{date}}", &date)
        .replace("{{time}}", &time)
        .replace("{{uuid}}", &uuid)
}

fn unix_days_to_ymd(days_since_epoch: u64) -> (u64, u64, u64) {
    let z = days_since_epoch as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let yr = y + if m <= 2 { 1 } else { 0 };
    (yr as u64, m as u64, d as u64)
}
