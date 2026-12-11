//! Word (.docx) adapter over the deep [`blocks`](crate::blocks) stream.
//!
//! Classification — tables with alignment, escaped pipes, footnote numbering,
//! headings, lists and Mermaid line anchors — happens once in `blocks`. This
//! module only translates the resulting blocks into `docx-rs` output
//! mechanics; diagrams come from the single [`render`](crate::render) seam.

use crate::blocks::{self, Block, ListKind};
use docx_rs::{AlignmentType, Docx, Paragraph, Pic, Run, Table, TableCell, TableRow};
use std::collections::HashMap;
use std::io::Cursor;

#[cfg(test)]
pub(crate) type Footnote = markdown::FootnoteDef;

/// Retained for tests that rewrite inline references directly; the
/// implementation is the single footnote rewriter behind the seam.
#[cfg(test)]
pub(crate) fn strip_footnote_refs(text: &str, footnotes: &[Footnote]) -> String {
    blocks::rewrite_footnote_refs(text, footnotes)
}

fn text_run(text: &str) -> Run {
    Run::new().add_text(text)
}

fn table_block(docx: Docx, header: &[String], rows: &[Vec<String>]) -> Docx {
    let mut data: Vec<Vec<String>> = vec![header.to_vec()];
    data.extend(rows.iter().cloned());
    let table_rows: Vec<TableRow> = data
        .into_iter()
        .map(|cells| {
            TableRow::new(
                cells
                    .iter()
                    .map(|c| {
                        TableCell::new().add_paragraph(
                            Paragraph::new().add_run(text_run(c.trim())),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    docx.add_table(Table::new(table_rows))
}

/// 把 Markdown 内容导出为 Word（.docx）文件的字节向量。
pub fn export_word(markdown: &str, title: &str) -> Result<Vec<u8>, String> {
    let document = blocks::classify(markdown, None);

    // Pre-render each Mermaid block once; the map is keyed by the line anchor
    // carried in the block stream, so no second parse of the Markdown occurs.
    let mut mermaid_pngs: HashMap<usize, Vec<u8>> = HashMap::new();
    for block in &document.blocks {
        if let Block::Mermaid(m) = block {
            if let Ok(png) = crate::render::render_mermaid_for_export(&m.source) {
                mermaid_pngs.insert(m.open_line, png);
            }
        }
    }

    let mut docx = Docx::new();
    docx = docx.add_paragraph(
        Paragraph::new().align(AlignmentType::Center).add_run(
            text_run(title).size(36).bold(),
        ),
    );

    for block in document.blocks {
        docx = match block {
            Block::Heading { level, text } => {
                let (style, size) = match level {
                    1 => ("Heading1", 32),
                    2 => ("Heading2", 28),
                    3 => ("Heading3", 24),
                    _ => ("Heading4", 22),
                };
                docx.add_paragraph(
                    Paragraph::new()
                        .style(style)
                        .add_run(text_run(&text).bold().size(size)),
                )
            }
            Block::Paragraph(text) => {
                if text.trim().is_empty() {
                    docx
                } else {
                    docx.add_paragraph(Paragraph::new().add_run(text_run(text.trim())))
                }
            }
            Block::Table(table) => table_block(docx, &table.header, &table.rows),
            Block::Image(image) => match image.bytes {
                Some(ref bytes) => {
                    let (w, h) = image.dimensions().unwrap_or((600, 400));
                    // EMU = 914400 per inch; scale pixels at 96 dpi.
                    let to_emu = |px: u32| -> u32 { ((px as f64 / 96.0) * 914400.0) as u32 };
                    let pic = Pic::new(bytes).size(to_emu(w), to_emu(h));
                    docx.add_paragraph(
                        Paragraph::new().add_run(Run::new().add_image(pic)),
                    )
                }
                None => docx,
            },
            Block::Mermaid(m) => {
                if let Some(png) = mermaid_pngs.get(&m.open_line) {
                    let pic = Pic::new(png).size(6 * 914400, 4 * 914400);
                    docx.add_paragraph(
                        Paragraph::new().add_run(Run::new().add_image(pic)),
                    )
                } else {
                    docx.add_paragraph(
                        Paragraph::new().add_run(text_run(
                            crate::render::diagram_unavailable_message(),
                        )),
                    )
                }
            }
            Block::Code { text, .. } => docx.add_paragraph(
                Paragraph::new().style("CodeBlock").add_run(
                    text_run(if text.is_empty() { " " } else { &text })
                        .fonts(docx_rs::RunFonts::new().ascii("Courier New")),
                ),
            ),
            Block::ListItem { kind, number, text } => {
                let (style, prefix) = match kind {
                    ListKind::Task(false) => ("ListTaskUnchecked", "☐ "),
                    ListKind::Task(true) => ("ListTaskChecked", "☑ "),
                    ListKind::Bullet => ("ListBullet", "• "),
                    ListKind::Numbered => ("ListNumber", ""),
                };
                let label = match number {
                    Some(n) => format!("{n}. "),
                    None => prefix.to_string(),
                };
                docx.add_paragraph(
                    Paragraph::new().style(style).add_run(text_run(&format!("{label}{text}"))),
                )
            }
        };
    }

    if !document.footnotes.is_empty() {
        docx = docx.add_paragraph(
            Paragraph::new().add_run(text_run("Footnotes").bold().size(24)),
        );
        for note in &document.footnotes {
            docx = docx.add_paragraph(
                Paragraph::new().add_run(text_run(&format!("[{}] {}", note.number, note.content))),
            );
        }
    }

    let xml_docx = docx.build();
    let mut buf = Vec::new();
    xml_docx
        .pack(Cursor::new(&mut buf))
        .map_err(|e| format!("pack error: {}", e))?;
    Ok(buf)
}

#[cfg(test)]
#[path = "word_tests.rs"]
mod tests;
