//! PDF export interface.
//!
//! The pipeline is two deep seams behind one narrow entry point:
//! `crate::blocks` classifies the Markdown once, and [`document`] composes the
//! result into a PDF while owning all printpdf state, page breaks, fonts and
//! placement. Everything else here is implementation detail; the public
//! [`export_pdf`] signature is unchanged for callers in other crates.

mod document;
mod font_file;
mod fonts;
mod strip;
mod text;
mod wrap;

/// 将 Markdown 文本导出为 PDF 文件，带基础文本排版。
pub fn export_pdf(
    markdown: &str,
    title: &str,
    output_path: &str,
    source_path: Option<&str>,
) -> Result<(), String> {
    let document = document::compose(markdown, title, source_path)?;
    document.save(output_path)
}
