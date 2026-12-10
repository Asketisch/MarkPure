//! Deep Markdown → blocks classification: the seam every text format shares.
//!
//! Input is classified once into headings, paragraphs, tables (per-column
//! alignment), numbered footnote references, images (alt, path, bytes and
//! pixel dimensions) and Mermaid sources with 1-based line anchors. HTML,
//! Word and PDF are adapters from this block stream to their own output
//! mechanics; the three table recognisers and the two footnote rewriters that
//! used to live in the format modules sit behind this seam.
//!
//! (HTML keeps the `markdown` crate's richer inline rendering for its body —
//! emphasis, KaTeX, raw HTML — and consumes the seam for diagram decisions;
//! Word and PDF consume the whole stream.)

use markdown::FootnoteDef;
use std::path::{Path, PathBuf};

pub(crate) type Footnote = FootnoteDef;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Table {
    pub(crate) header: Vec<String>,
    pub(crate) aligns: Vec<Align>,
    pub(crate) rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Image {
    pub(crate) alt: String,
    pub(crate) path: String,
    pub(crate) bytes: Option<Vec<u8>>,
    pub(crate) line: usize,
    pub(crate) index: usize,
}

impl Image {
    /// Pixel dimensions decoded from the loaded bytes, when available.
    pub(crate) fn dimensions(&self) -> Option<(u32, u32)> {
        let img = image::load_from_memory(self.bytes.as_ref()?).ok()?;
        Some((img.width(), img.height()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mermaid {
    pub(crate) source: String,
    pub(crate) open_line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKind {
    Bullet,
    Task(bool),
    Numbered,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Block {
    Heading { level: u8, text: String },
    Paragraph(String),
    Table(Table),
    Image(Image),
    Mermaid(Mermaid),
    Code { lang: String, text: String },
    ListItem { kind: ListKind, text: String, number: Option<String> },
}

#[derive(Debug, Clone)]
pub(crate) struct Document {
    pub(crate) blocks: Vec<Block>,
    pub(crate) footnotes: Vec<Footnote>,
}

// ---- recognition primitives (the old per-format recognisers) --------------

/// A table row starts and ends with `|` and contains at least two pipes.
fn is_table_row(line: &str) -> bool {
    let t = line.trim();
    t.len() > 1 && t.starts_with('|') && t.ends_with('|')
}

/// A cell of a Markdown alignment row (`---`, `:---`, `---:`, `:---:`).
fn alignment_cell(cell: &str) -> Option<Align> {
    let c = cell.trim();
    if c.is_empty() || !c.contains('-') || !c.chars().all(|ch| ch == '-' || ch == ':') {
        return None;
    }
    Some(match (c.starts_with(':'), c.ends_with(':')) {
        (true, true) => Align::Center,
        (true, false) => Align::Left,
        (false, true) => Align::Right,
        (false, false) => Align::None,
    })
}

/// Split a row on unescaped pipes. `\|` is a literal pipe and `\\` a literal
/// backslash — the Word adapter honoured escapes while PDF did not; the seam
/// now gives both the same answer.
fn split_table_row(line: &str) -> Vec<String> {
    let inner = line.trim();
    let inner = inner.strip_prefix('|').unwrap_or(inner);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('|') => cur.push('|'),
                Some('\\') => cur.push('\\'),
                Some(other) => { cur.push('\\'); cur.push(other); }
                None => cur.push('\\'),
            }
            continue;
        }
        if c == '|' {
            cells.push(std::mem::take(&mut cur).trim().to_string());
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn build_table(rows: Vec<Vec<String>>) -> Table {
    let mut iter = rows.into_iter();
    let header = iter.next().unwrap_or_default();
    let mut aligns = vec![Align::None; header.len()];
    let mut data = Vec::new();
    if let Some(second) = iter.next() {
        if !second.is_empty() && second.iter().all(|c| alignment_cell(c).is_some()) {
            aligns = second.iter().map(|c| alignment_cell(c).unwrap()).collect();
            aligns.resize(header.len(), Align::None);
            data.extend(iter);
        } else {
            data.push(second);
            data.extend(iter);
        }
    }
    Table { header, aligns, rows: data }
}

/// Rewrite `[^label]` references to the document-order number assigned by
/// `collect_footnotes`. Unknown labels are kept intact so a broken reference
/// is visible in the export. This is the single footnote rewriter.
pub(crate) fn rewrite_footnote_refs(text: &str, footnotes: &[Footnote]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some(rest) = text[i..].strip_prefix("[^") {
            if let Some(close) = rest.find(']') {
                let label = &rest[..close];
                if let Some(note) = footnotes.iter().find(|f| f.label == label) {
                    out.push('[');
                    out.push_str(&note.number.to_string());
                    out.push(']');
                    // skip `[^` (2) + label + `]` (1)
                    i += close + 3;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Extract inline `![alt](path)` pairs from one line, in source order.
fn extract_inline_images(line: &str) -> Vec<(String, String)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 < bytes.len() {
        if bytes[i] == b'!' && bytes[i + 1] == b'[' {
            let alt_start = i + 2;
            let mut j = alt_start;
            while j < bytes.len() && bytes[j] != b']' { j += 1; }
            if j + 1 < bytes.len() && bytes[j + 1] == b'(' {
                let path_start = j + 2;
                let mut k = path_start;
                while k < bytes.len() && bytes[k] != b')' { k += 1; }
                if k < bytes.len() {
                    out.push((line[path_start..k].trim().to_string(), line[alt_start..j].to_string()));
                    i = k + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Read a local image; remote / embedded sources are rejected so exports
/// stay offline-safe. Relative paths resolve against the Markdown file.
fn load_image_bytes(path: &str, source_path: Option<&str>) -> Option<Vec<u8>> {
    if path.starts_with("http://") || path.starts_with("https://") || path.starts_with("data:") {
        return None;
    }
    let resolved = match source_path {
        Some(src) => {
            let base = Path::new(src).parent().unwrap_or_else(|| Path::new("."));
            if Path::new(path).is_absolute() { PathBuf::from(path) } else { base.join(path) }
        }
        None => PathBuf::from(path),
    };
    std::fs::read(resolved).ok()
}

fn starts_block(t: &str) -> bool {
    t.is_empty()
        || t.starts_with("```")
        || is_table_row(t)
        || t.starts_with("# ")
        || t.starts_with("## ")
        || t.starts_with("### ")
        || t.starts_with("#### ")
        || t.starts_with("- ")
}

fn push_images(
    blocks: &mut Vec<Block>,
    line: &str,
    line_number: usize,
    source_path: Option<&str>,
) {
    for (idx, (path, alt)) in extract_inline_images(line).into_iter().enumerate() {
        blocks.push(Block::Image(Image {
            bytes: load_image_bytes(&path, source_path),
            alt,
            path,
            line: line_number,
            index: idx,
        }));
    }
}

// ---- the one classification pass ------------------------------------------

/// Classify `markdown` once. `source_path` lets the seam load inline images
/// relative to the source file; pass `None` for formats that do not embed
/// them.
pub(crate) fn classify(markdown: &str, source_path: Option<&str>) -> Document {
    let footnotes = markdown::collect_footnotes(markdown);
    let lines: Vec<&str> = markdown.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line_number = i + 1;
        let trimmed = lines[i].trim();

        // Images on this line precede its text (the PDF adapter stacks them
        // before the paragraph, in index order — never HashMap order).
        push_images(&mut blocks, lines[i], line_number, source_path);

        if trimmed.starts_with("```mermaid") {
            let open_line = line_number;
            i += 1;
            let mut source = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                source.push(lines[i]);
                i += 1;
            }
            if i < lines.len() { i += 1; }
            blocks.push(Block::Mermaid(Mermaid { source: source.join("\n"), open_line }));
            continue;
        }
        if trimmed.starts_with("```") {
            let lang = trimmed.trim_start_matches("```").trim().to_string();
            i += 1;
            let mut code = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            if i < lines.len() { i += 1; }
            blocks.push(Block::Code { lang, text: code.join("\n") });
            continue;
        }
        if is_table_row(trimmed) {
            let mut rows = Vec::new();
            while i < lines.len() && is_table_row(lines[i].trim()) {
                rows.push(split_table_row(lines[i].trim()));
                i += 1;
            }
            blocks.push(Block::Table(build_table(rows)));
            continue;
        }
        if let Some(level) = heading_level(trimmed) {
            let text = trimmed[level as usize + 1..].trim();
            blocks.push(Block::Heading {
                level,
                text: rewrite_footnote_refs(text, &footnotes),
            });
            i += 1;
            continue;
        }
        if let Some((kind, number, text)) = list_item(trimmed) {
            blocks.push(Block::ListItem {
                kind,
                number,
                text: rewrite_footnote_refs(text, &footnotes),
            });
            i += 1;
            continue;
        }
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Paragraph: join consecutive plain lines with a space. Images on
        // consumed lines are emitted before the paragraph, in line order.
        let mut para = Vec::new();
        para.push(rewrite_footnote_refs(trimmed, &footnotes));
        i += 1;
        while i < lines.len() {
            let t = lines[i].trim();
            if starts_block(t) { break; }
            push_images(&mut blocks, lines[i], i + 1, source_path);
            para.push(rewrite_footnote_refs(t, &footnotes));
            i += 1;
        }
        blocks.push(Block::Paragraph(para.join(" ")));
    }

    Document { blocks, footnotes }
}

fn heading_level(trimmed: &str) -> Option<u8> {
    for level in (1..=4u8).rev() {
        let prefix = format!("{} ", "#".repeat(level as usize));
        if trimmed.starts_with(&prefix) {
            return Some(level);
        }
    }
    None
}

fn list_item(trimmed: &str) -> Option<(ListKind, Option<String>, &str)> {
    if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
        return Some((ListKind::Task(false), None, rest));
    }
    if let Some(rest) = trimmed.strip_prefix("- [x] ") {
        return Some((ListKind::Task(true), None, rest));
    }
    if let Some(rest) = trimmed.strip_prefix("- ") {
        return Some((ListKind::Bullet, None, rest));
    }
    let (num, rest) = trimmed.split_once('.')?;
    if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) && rest.starts_with(' ') {
        return Some((ListKind::Numbered, Some(num.to_string()), rest.trim()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_honours_alignment_and_escaped_pipes() {
        let doc = classify("| 列 A | 列 B |\n| :--- | ---: |\n| a\\|b | v |\n", None);
        let Block::Table(t) = &doc.blocks[0] else { panic!("no table") };
        assert_eq!(t.header, vec!["列 A", "列 B"]);
        assert_eq!(t.aligns, vec![Align::Left, Align::Right]);
        assert_eq!(t.rows, vec![vec!["a|b", "v"]]);
    }

    #[test]
    fn blocks_preserve_table_before_heading() {
        let doc = classify("| A |\n| --- |\n| 1 |\n\n## 之后的标题\n", None);
        let kinds: Vec<&str> = doc.blocks.iter().map(|b| match b {
            Block::Table(_) => "table",
            Block::Heading { .. } => "heading",
            _ => "other",
        }).collect();
        assert_eq!(kinds, vec!["table", "heading"]);
    }

    #[test]
    fn footnote_refs_are_numbered_and_unknown_kept() {
        let notes = vec![FootnoteDef { label: "a".into(), content: "def".into(), number: 1 }];
        assert_eq!(rewrite_footnote_refs("see [^a] now", &notes), "see [1] now");
        assert_eq!(rewrite_footnote_refs("see [^x] now", &notes), "see [^x] now");
        let doc = classify("Body [^a].\n\n[^a]: def\n", None);
        assert!(matches!(&doc.blocks[0], Block::Paragraph(t) if t == "Body [1]."));
        assert_eq!(doc.footnotes.len(), 1);
    }

    #[test]
    fn images_carry_alt_path_line_index_and_dimensions() {
        let dir = std::env::temp_dir().join("markpure-blocks-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pixel.png");
        let img: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(3, 2, image::Rgba([0, 0, 0, 255]));
        let dyn_img: image::DynamicImage = img.into();
        let mut buf = Vec::new();
        dyn_img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
        std::fs::write(&path, &buf).unwrap();
        let md = format!("before\n\n![alt]({})\n", path.display());
        let doc = classify(&md, Some(path.to_str().unwrap()));
        let imgs: Vec<&Image> = doc.blocks.iter().filter_map(|b| match b {
            Block::Image(im) => Some(im),
            _ => None,
        }).collect();
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].alt, "alt");
        assert_eq!((imgs[0].line, imgs[0].index), (3, 0));
        assert_eq!(imgs[0].dimensions(), Some((3, 2)));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn mermaid_carries_its_open_line_anchor() {
        let doc = classify("# C\n\n```mermaid\nflowchart TD\nA --> B\n```\n", None);
        let Block::Mermaid(m) = doc.blocks.last().unwrap() else { panic!("no mermaid") };
        assert_eq!(m.open_line, 3);
        assert_eq!(m.source, "flowchart TD\nA --> B");
    }

    #[test]
    fn list_items_preserve_real_numbers() {
        let doc = classify("5. first\n10. tenth\n- [x] done\n", None);
        let numbers: Vec<Option<&str>> = doc.blocks.iter().filter_map(|b| match b {
            Block::ListItem { number, .. } => Some(number.as_deref()),
            _ => None,
        }).collect();
        assert_eq!(numbers, vec![Some("5"), Some("10"), None]);
    }
}
