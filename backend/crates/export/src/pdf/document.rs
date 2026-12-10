//! Deep PDF document composition.
//!
//! This module owns every mutable piece of printpdf state (document, page and
//! layer index, cursor, margins, fonts), the page-break policy, and the
//! placement of text, images, tables and footnotes. Callers consume one narrow
//! seam: [`compose`] takes already-classified blocks plus a destination and
//! returns a composed document. The old loop threaded those variables through
//! eight helpers; the recent bug classes (image markers, separators, image
//! ordering, diagram fallback) all lived in that shallow seam and now have one
//! owner.

use printpdf::image_crate::load_from_memory;
use printpdf::{Image, ImageTransform, Mm, PdfDocumentReference, PdfLayerIndex, PdfPageIndex};
use std::fs::File;
use std::io::BufWriter;

use super::strip::strip_markdown;
use super::text::FontSet;
use crate::blocks::{self, Block, Document as BlocksDocument, Footnote, Table as BlocksTable};
use crate::script::wrap_text;

const PAGE_WIDTH: f32 = 210.0;
const PAGE_HEIGHT: f32 = 297.0;
const MARGIN: f32 = 20.0;
const TOP: f32 = 277.0;
const LINE_HEIGHT: f32 = 5.0;

/// A recorded placement — the seam's observable output, used by tests to
/// assert real geometry instead of grepping raw PDF bytes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Placement {
    Text { text: String, x: f32, y: f32, size: f32, bold: bool },
    Image { x: f32, y: f32, width: f32, height: f32 },
    PageBreak,
}

pub(crate) struct PdfDocument {
    doc: PdfDocumentReference,
    page_idx: PdfPageIndex,
    layer_idx: PdfLayerIndex,
    y: f32,
    content_width: f32,
    fonts: FontSet,
    placements: Vec<Placement>,
}

impl PdfDocument {
    fn new(title: &str, whole_text: &str) -> Result<Self, String> {
        let (mut doc, page_idx, layer_idx) =
            printpdf::PdfDocument::new(title, Mm(PAGE_WIDTH), Mm(PAGE_HEIGHT), "Layer 1");
        // The CJK probe lives behind the `script` seam, not in the caller.
        let fonts = FontSet::load(&mut doc, whole_text)?;
        Ok(Self {
            doc,
            page_idx,
            layer_idx,
            y: TOP,
            content_width: PAGE_WIDTH - 2.0 * MARGIN,
            fonts,
            placements: Vec::new(),
        })
    }

    fn new_page(&mut self) {
        let (p, l) = self.doc.add_page(Mm(PAGE_WIDTH), Mm(PAGE_HEIGHT), "Layer 1");
        self.page_idx = p;
        self.layer_idx = l;
        self.y = TOP;
        self.placements.push(Placement::PageBreak);
    }

    /// Page-break policy in one place: ensure `needed` mm of vertical room.
    fn ensure_room(&mut self, needed: f32) {
        if self.y - needed < MARGIN {
            self.new_page();
        }
    }

    fn draw(&mut self, text: &str, size: f32, x: f32, bold: bool) {
        let layer = self.doc.get_page(self.page_idx).get_layer(self.layer_idx);
        self.fonts.draw_line(&layer, text, size, x, self.y, bold);
        self.placements.push(Placement::Text {
            text: text.to_string(),
            x,
            y: self.y,
            size,
            bold,
        });
    }

    fn draw_wrapped(&mut self, text: &str, size: f32, x: f32, bold: bool) {
        let per_line = (self.content_width / (size * 0.35)) as usize;
        for line in wrap_text(text, per_line.max(20)) {
            self.ensure_room(LINE_HEIGHT);
            self.draw(&line, size, x, bold);
            self.y -= LINE_HEIGHT;
        }
    }

    fn place_paragraph(&mut self, text: &str, size: f32, bold: bool) {
        let clean = strip_markdown(text);
        self.draw_wrapped(&clean, size, MARGIN, bold);
    }

    fn place_table(&mut self, table: &BlocksTable) {
        if table.header.is_empty() {
            return;
        }
        let col_width = (self.content_width / table.header.len() as f32).min(80.0);
        let char_limit = ((col_width / 3.5) as usize).max(4);
        self.place_table_row(&table.header, col_width, char_limit, true);
        for row in &table.rows {
            self.place_table_row(row, col_width, char_limit, false);
        }
        self.y -= LINE_HEIGHT * 0.5; // small gap after the table
    }

    fn place_table_row(&mut self, cols: &[String], col_width: f32, char_limit: usize, bold: bool) {
        self.ensure_room(5.0);
        for (i, cell) in cols.iter().enumerate() {
            let text = if cell.chars().count() > char_limit {
                let mut s: String = cell.chars().take(char_limit).collect();
                s.push('…');
                s
            } else {
                cell.clone()
            };
            self.draw(&text, 8.5, MARGIN + i as f32 * col_width, bold);
        }
        self.y -= 5.5;
    }

    fn place_image_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        let dyn_img = load_from_memory(bytes).map_err(|e| format!("PNG decode error: {}", e))?;
        let img = Image::from_dynamic_image(&dyn_img);
        let (src_w, src_h) = (dyn_img.width() as f32, dyn_img.height() as f32);
        if src_w <= 0.0 || src_h <= 0.0 {
            return Err("invalid PNG dimensions".into());
        }
        let scale = self.content_width / src_w;
        let drawn_h = (src_h * scale).min(220.0);
        self.ensure_room(drawn_h);
        let target_y = self.y;
        let layer = self.doc.get_page(self.page_idx).get_layer(self.layer_idx);
        img.add_to_layer(
            layer,
            ImageTransform {
                translate_x: Some(Mm(MARGIN)),
                translate_y: Some(Mm(target_y - drawn_h)),
                scale_x: Some(scale),
                scale_y: Some(scale),
                dpi: Some(300.0),
                rotate: None,
            },
        );
        self.placements.push(Placement::Image {
            x: MARGIN,
            y: target_y - drawn_h,
            width: self.content_width,
            height: drawn_h,
        });
        self.y -= drawn_h + LINE_HEIGHT;
        Ok(())
    }

    fn place_block(&mut self, block: Block) {
        match block {
            Block::Heading { level, text } => {
                let size = match level { 1 => 16.0, 2 => 14.0, 3 => 12.0, _ => 11.0 };
                self.place_paragraph(&text, size, true);
            }
            Block::Paragraph(text) => self.place_paragraph(&text, 9.0, false),
            Block::Table(table) => self.place_table(&table),
            Block::Image(image) => {
                if let Some(bytes) = image.bytes {
                    if self.place_image_bytes(&bytes).is_err() {
                        self.draw_wrapped("[Image embed error]", 9.0, MARGIN, false);
                    }
                }
            }
            Block::Mermaid(m) => {
                match crate::render::render_mermaid_for_export(&m.source) {
                    Ok(png) if self.place_image_bytes(&png).is_ok() => {}
                    _ => self.draw_wrapped(
                        crate::render::diagram_unavailable_message(),
                        9.0,
                        MARGIN,
                        false,
                    ),
                }
            }
            Block::Code { text, .. } => {
                let clean = strip_markdown(&text);
                self.draw_wrapped(&clean, 9.0, MARGIN, false);
            }
            Block::ListItem { number, text, .. } => {
                let label = match number {
                    Some(n) => format!("{n}. {text}"),
                    None => format!("• {text}"),
                };
                self.place_paragraph(&label, 9.0, false);
            }
        }
    }

    fn place_footnotes(&mut self, notes: &[Footnote]) {
        if notes.is_empty() {
            return;
        }
        if self.y < MARGIN + LINE_HEIGHT * 3.0 {
            self.new_page();
        }
        self.y -= LINE_HEIGHT;
        self.draw("Footnotes", 11.0, MARGIN, true);
        self.y -= LINE_HEIGHT;
        for note in notes {
            let header = format!("[{}] {}", note.number, note.content);
            self.draw_wrapped(&header, 9.0, MARGIN, false);
            self.y -= LINE_HEIGHT * 0.3;
        }
    }

    #[cfg(test)]
    pub(crate) fn placements(&self) -> &[Placement] {
        &self.placements
    }

    pub(crate) fn save(self, output_path: &str) -> Result<(), String> {
        let tmp_path = format!("{}.tmp", output_path);
        let result: Result<(), String> = (|| {
            let file = File::create(&tmp_path).map_err(|e| e.to_string())?;
            self.doc.save(&mut BufWriter::new(file)).map_err(|e| e.to_string())
        })();
        match result {
            Ok(()) => std::fs::rename(&tmp_path, output_path).map_err(|e| e.to_string()),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_path);
                Err(e)
            }
        }
    }
}

/// The single narrow seam: classification and placement behind one interface.
pub(crate) fn compose(
    markdown: &str,
    title: &str,
    source_path: Option<&str>,
) -> Result<PdfDocument, String> {
    let BlocksDocument { blocks, footnotes } = blocks::classify(markdown, source_path);
    let mut pdf = PdfDocument::new(title, markdown)?;
    for block in blocks {
        pdf.place_block(block);
    }
    pdf.place_footnotes(&footnotes);
    Ok(pdf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(w, h, Rgba([0, 0, 0, 255]));
        let dyn_img: image::DynamicImage = img.into();
        let mut buf = Vec::new();
        dyn_img
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        buf
    }

    fn tmp_image(name: &str, w: u32, h: u32) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("markpure-pdf-place-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, png(w, h)).unwrap();
        path
    }

    #[test]
    fn inline_image_is_placed_before_text_with_real_geometry() {
        let img = tmp_image("pixel.png", 4, 2);
        let md = format!("before\n\n![alt]({})\n\nafter", img.display());
        let pdf = compose(&md, "T", Some(img.to_str().unwrap())).expect("compose");
        let images: Vec<&Placement> = pdf.placements().iter()
            .filter(|p| matches!(p, Placement::Image { .. })).collect();
        assert_eq!(images.len(), 1, "one inline image should be placed");
        let Placement::Image { x, y, width, height } = images[0] else { unreachable!() };
        assert_eq!(*x, MARGIN);
        assert_eq!(*width, pdf.content_width);
        assert!(*height <= 220.0 && *y < TOP, "image should consume vertical space");
        let texts: Vec<&str> = pdf.placements().iter().filter_map(|p| match p {
            Placement::Text { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        let img_pos = pdf.placements().iter().position(|p| matches!(p, Placement::Image { .. })).unwrap();
        let after_pos = pdf.placements().iter().position(|p| matches!(p, Placement::Text { text, .. } if text == "after")).unwrap();
        assert!(img_pos < after_pos && texts.contains(&"before"));
        std::fs::remove_file(&img).ok();
    }

    #[test]
    fn multiple_images_on_one_line_keep_index_order() {
        let a = tmp_image("a.png", 4, 2);
        let b = tmp_image("b.png", 6, 6);
        let md = format!("![a]({})\n![b]({})", a.display(), b.display());
        let pdf = compose(&md, "T", None).expect("compose");
        let heights: Vec<f32> = pdf.placements().iter().filter_map(|p| match p {
            Placement::Image { height, .. } => Some(*height),
            _ => None,
        }).collect();
        assert_eq!(heights.len(), 2);
        assert!(heights[0] < heights[1], "images must stack in source index order");
        std::fs::remove_file(&a).ok();
        std::fs::remove_file(&b).ok();
    }

    #[test]
    fn table_separator_is_not_a_data_row() {
        let pdf = compose("| A | B |\n| --- | :---: |\n| 1 | 2 |\n", "T", None).expect("compose");
        let texts: Vec<&str> = pdf.placements().iter().filter_map(|p| match p {
            Placement::Text { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        assert!(texts.contains(&"A") && texts.contains(&"1"));
        assert!(!texts.iter().any(|t| t.contains("---")), "separator leaked as data");
    }

    #[test]
    fn long_document_triggers_page_break_policy() {
        let md = "long line of text\n".repeat(400);
        let pdf = compose(&md, "T", None).expect("compose");
        assert!(pdf.placements().iter().any(|p| matches!(p, Placement::PageBreak)));
    }

    #[test]
    fn mermaid_unavailable_uses_the_single_policy() {
        let _guard = crate::render::backend_guard(crate::render::Backend::Unavailable);
        let md = "```mermaid\nflowchart LR\nA --> B\n```\n";
        let pdf = compose(md, "T", None).expect("compose");
        let texts: Vec<&str> = pdf.placements().iter().filter_map(|p| match p {
            Placement::Text { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        assert!(texts.iter().any(|t| t.contains("Mermaid diagram unavailable")));
    }
}
