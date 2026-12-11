//! 图片资源管理。图片归一化（剥离 data URL → base64 解码 → MIME 检测 →
//! 安全命名）由 `ingest` 深模块统一实现，本地 / data-URI / 远程三种模式
//! 都是它下游的适配器；文件信息与远程传输各自独立。公共入口从 crate 根导出。

mod file_info;
mod ingest;
mod remote;

pub use file_info::{
    get_file_info, is_file_modified, is_file_readonly, track_file, untrack_file, FileInfo,
};
pub use remote::{upload_image_remote, RemoteUploadResult};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid image data")]
    InvalidImage,
    #[error("Unsupported image format")]
    UnsupportedFormat,
    /// 主机时钟早于 1970-01-01 时走错误路径而不是 panic。
    #[error("System clock is set before the Unix epoch")]
    ClockBeforeEpoch,
}

/// 保存粘贴图片的结果（公共签名保持不变）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedImage {
    pub path: String,
    pub relative_path: String,
    pub file_name: String,
}

/// 图片粘贴模式（公共签名保持不变）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ImagePasteMode {
    /// 保存到本地 .assets/images 目录
    Local,
    /// 作为 base64 data URI 嵌入
    Base64,
    /// 通过远程上传（返回 URL）
    Remote,
}

/// 公共入口：本地模式。归一化后交给 `ingest::save_local` 适配器。
pub fn save_pasted_image(
    workspace_path: &str,
    base64_data: &str,
    original_name: Option<&str>,
) -> Result<SavedImage, Error> {
    let img = ingest::normalize(base64_data, original_name)?;
    ingest::save_local(&img, workspace_path)
}

/// 公共入口：data-URI 模式。归一化后交给 `ingest::to_data_uri` 适配器。
pub fn image_to_base64(base64_data: &str) -> Result<String, Error> {
    let img = ingest::normalize(base64_data, None)?;
    Ok(ingest::to_data_uri(&img))
}

/// 兼容入口：从输入检测 MIME。与 magic bytes 检测共用同一实现，
/// 不再存在"base64 前缀检测"与"字节检测"互相矛盾的问题。
pub fn detect_image_format(data: &str) -> Option<&'static str> {
    ingest::detect_mime_from_input(data)
}

/// 兼容入口：MIME → 扩展名。
pub fn extension_from_mime(mime: &str) -> &'static str {
    ingest::extension_from_mime(mime)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
        0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78,
        0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92,
        0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn save_pasted_image_contained_in_assets_dir() {
        // 恶意 original_name 不得把文件写到 .assets/images 之外。
        let dir = std::env::temp_dir().join(format!("markpure-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, PNG_1X1);
        let saved = save_pasted_image(dir.to_str().unwrap(), &b64, Some("../../evil.png"))
            .expect("save should succeed");
        let assets_dir = dir.join(".assets").join("images");
        let canonical = std::fs::canonicalize(&saved.path).unwrap();
        let base = std::fs::canonicalize(&assets_dir).unwrap();
        assert!(canonical.starts_with(&base), "image escaped assets dir: {}", saved.path);
        assert!(!saved.path.contains(".."));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn format_detectors_agree() {
        // 两个旧的 MIME 检测器（base64 前缀 vs magic bytes）曾给出不同结果。
        // 现在两个公共入口都归一到同一个 seam：对同一张 PNG 必须一致。
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, PNG_1X1);
        assert_eq!(detect_image_format(&b64), Some("image/png"));
        let uri = image_to_base64(&b64).unwrap();
        assert_eq!(detect_image_format(&uri), Some("image/png"));
    }
}
