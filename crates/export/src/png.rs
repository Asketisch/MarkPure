//! Narrow save adapter for PNG export.
//!
//! All rendering decisions and offscreen raster mechanics live in the deep
//! [`render`](crate::render) module. This module's only job is to validate a
//! PNG byte stream and write it to disk, and to keep the historical public
//! entry points stable by re-exporting the render seam.

use mt_core::theme::ThemeId;
use std::path::Path;

pub use crate::render::{render_markdown_to_png_bytes, render_mermaid_diagram_to_png};

/// 校验 `png_bytes` 是真实 PNG 后再写入 `output_path`。字节串无法
/// 按 PNG 解码、或文件系统拒绝写入时，返回带可读信息的 `Err`。
pub fn export_png_save(png_bytes: &[u8], output_path: &str) -> Result<(), String> {
    // PNG 签名固定 8 字节。更短的载荷即为损坏数据——不必动用更重的
    // 解码器，直接拒绝。
    if png_bytes.len() < 8 {
        return Err(format!(
            "PNG payload too short: {} bytes (expected at least 8)",
            png_bytes.len()
        ));
    }

    // 无需解码重编码的轻量校验：用 `ImageReader` 打开并读取文件头，
    // 让格式探测暴露任何错误即可，我们并不需要解码后的图片。
    image::ImageReader::new(std::io::Cursor::new(png_bytes))
        .with_guessed_format()
        .map_err(|e| format!("PNG format probe failed: {e}"))?
        .decode()
        .map_err(|e| format!("invalid PNG bytes: {e}"))?;

    // `image` crate 可能规范化格式，但 PNG 往返是无损的，因此直接
    // 持久化原始字节即可——它们已经是合法数据。
    std::fs::write(Path::new(output_path), png_bytes)
        .map_err(|e| format!("write {output_path}: {e}"))?;

    Ok(())
}

/// 纯 Rust 将 Markdown 离屏渲染并保存为 PNG 文件。
pub fn export_png_from_markdown(
    markdown: &str,
    theme_id: Option<ThemeId>,
    output_path: &str,
) -> Result<(), String> {
    let bytes = render_markdown_to_png_bytes(markdown, theme_id)?;
    export_png_save(&bytes, output_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn transparent_1x1_png() -> Vec<u8> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(1, 1, Rgba([0, 0, 0, 0]));
        let dyn_img: image::DynamicImage = img.into();
        let mut buf = Vec::new();
        dyn_img
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .expect("encode 1×1 PNG");
        buf
    }

    #[test]
    fn accepts_valid_png() {
        let bytes = transparent_1x1_png();
        let tmp = std::env::temp_dir().join("markpure_png_valid_test.png");
        export_png_save(&bytes, tmp.to_str().unwrap())
            .expect("valid PNG should be accepted");
        let on_disk = std::fs::read(&tmp).expect("file should exist");
        assert_eq!(on_disk, bytes, "bytes should match");
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn rejects_truncated_payload() {
        let truncated = &[0x89, 0x50, 0x4e, 0x47][..];
        let tmp = std::env::temp_dir().join("markpure_png_short_test.png");
        let err = export_png_save(truncated, tmp.to_str().unwrap())
            .expect_err("short payload should be rejected");
        assert!(err.contains("too short"), "unexpected error: {err}");
        assert!(!tmp.exists(), "file should not be created on error");
    }

    #[test]
    fn rejects_non_png_bytes() {
        let bytes = b"definitely not a PNG payload";
        let tmp = std::env::temp_dir().join("markpure_png_invalid_test.png");
        let err = export_png_save(bytes, tmp.to_str().unwrap())
            .expect_err("non-PNG bytes should be rejected");
        assert!(err.contains("invalid PNG"), "unexpected error: {err}");
        assert!(!tmp.exists(), "file should not be created on error");
    }

    #[test]
    fn rejects_invalid_output_path() {
        let bytes = transparent_1x1_png();
        let err = export_png_save(&bytes, "/nonexistent/dir/x.png")
            .expect_err("bad path should be rejected");
        assert!(err.contains("write"), "unexpected error: {err}");
    }

    #[test]
    fn pure_rust_markdown_to_png_renders_valid_image() {
        let md = "# MarkPure\n\nPure-Rust GPU & offscreen rendering with $E = mc^2$.\n\n```rust\nfn main() {}\n```\n";
        let bytes = render_markdown_to_png_bytes(md, Some(ThemeId::Light))
            .expect("pure-Rust PNG render");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = image::load_from_memory(&bytes).expect("decode rendered PNG");
        assert!(decoded.width() >= 900);
        assert!(decoded.height() >= 200);
    }

    #[test]
    fn pure_rust_mermaid_renders_valid_png() {
        let bytes = render_mermaid_diagram_to_png("flowchart LR\nA[Input] --> B[Output]")
            .expect("pure-Rust mermaid PNG");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = image::load_from_memory(&bytes).expect("decode mermaid PNG");
        assert!(decoded.width() > 100 && decoded.height() > 60);
    }
}
