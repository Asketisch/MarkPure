//! 图片归一化 seam。
//!
//! 所有来源（本地粘贴、data URI、远程上传）先归一成同一个值
//! `NormalizedImage { bytes, mime, file_name }`，再由三个适配器消费。
//! data URL 剥离、base64 解码、MIME 检测、安全时间戳命名只在此实现一次，
//! 消除"前缀检测"与"字节检测"给出不同 MIME 的分歧。

use crate::Error;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 归一化后的图片值：原始字节 + MIME + 安全时间戳文件名。
#[derive(Debug, Clone)]
pub(crate) struct NormalizedImage {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub file_name: String,
}

/// 唯一的归一化入口：剥离 data URL 前缀 → base64 解码 →
/// magic bytes 检测 MIME → 安全时间戳命名。
pub(crate) fn normalize(input: &str, original_name: Option<&str>) -> Result<NormalizedImage, Error> {
    let bytes = decode_base64(input)?;
    let mime = detect_mime(&bytes).unwrap_or("image/png");
    Ok(NormalizedImage {
        bytes,
        mime,
        file_name: safe_file_name(original_name, mime),
    })
}

/// 从输入（可带 data URL 前缀）检测 MIME，供公共兼容入口使用。
pub(crate) fn detect_mime_from_input(input: &str) -> Option<&'static str> {
    let bytes = decode_base64(input).ok()?;
    detect_mime(&bytes)
}

/// 本地磁盘适配器：把归一化的图片写入 `.assets/images`。
pub(crate) fn save_local(img: &NormalizedImage, workspace_path: &str) -> Result<crate::SavedImage, Error> {
    let assets_dir = PathBuf::from(workspace_path).join(".assets").join("images");
    std::fs::create_dir_all(&assets_dir)?;
    let file_path = assets_dir.join(&img.file_name);
    std::fs::write(&file_path, &img.bytes)?;
    Ok(crate::SavedImage {
        path: file_path.to_string_lossy().to_string(),
        relative_path: format!(".assets/images/{}", img.file_name),
        file_name: img.file_name.clone(),
    })
}

/// data-URI 适配器：把归一化的图片重新编码为 data URI。
pub(crate) fn to_data_uri(img: &NormalizedImage) -> String {
    let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &img.bytes);
    format!("data:{};base64,{}", img.mime, encoded)
}

/// 远程上传适配器：从归一化值构造 multipart 请求体（纯函数，可测试）。
pub(crate) fn build_multipart(img: &NormalizedImage, boundary: &str) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            boundary, img.file_name, img.mime
        )
        .as_bytes(),
    );
    body.extend_from_slice(&img.bytes);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());
    body
}

/// 剥离可选的 data URL 前缀，得到纯 base64。
fn strip_data_url(input: &str) -> &str {
    if input.contains(',') {
        input.split(',').nth(1).unwrap_or(input)
    } else {
        input
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, Error> {
    base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        strip_data_url(input),
    )
    .map_err(|_| Error::InvalidImage)
}

/// MIME 检测的唯一实现：magic bytes。早期版本另有一个按 base64 前缀
/// 检测的函数，两者会对同一张图给出不同 MIME——统一到这里。
pub(crate) fn detect_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 {
        return None;
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return Some("image/png");
    }
    if bytes.starts_with(b"GIF") {
        return Some("image/gif");
    }
    if &bytes[0..4] == b"RIFF" && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/ico");
    }
    if bytes.starts_with(b"<?xml") || bytes.starts_with(b"<svg") {
        return Some("image/svg+xml");
    }
    None
}

/// MIME → 扩展名。
pub(crate) fn extension_from_mime(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/ico" => "ico",
        "image/svg+xml" => "svg",
        _ => "png",
    }
}

/// 唯一的时间戳生成实现。混入进程内单调计数器，同毫秒粘贴不覆盖。
pub(crate) fn generate_timestamp() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FILE_SEQ: AtomicU64 = AtomicU64::new(0);

    // 时钟早于 Unix 纪元时回退到 0，而不是让整条 IPC 管道 panic。
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let rand_part =
        ((now as u64).wrapping_mul(2654435761) ^ seq.wrapping_mul(0x9E3779B97F4A7C15)) & 0xFFFF;
    format!("{:x}{:04x}", now, rand_part)
}

/// 安全文件名：`sanitize_name_stem(original)` + 时间戳 + 扩展名。
/// `original_name` 来自前端/剪贴板，不可信——必须消毒以防目录穿越。
fn safe_file_name(original_name: Option<&str>, mime: &str) -> String {
    let ext = extension_from_mime(mime);
    match original_name {
        Some(name) => format!("{}_{}.{}", sanitize_name_stem(name), generate_timestamp(), ext),
        None => format!("image_{}.{}", generate_timestamp(), ext),
    }
}

/// 只取最后一个路径分量、剥离扩展名、白名单字符，空结果回退 `image`。
pub(crate) fn sanitize_name_stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let without_ext = base.rsplit_once('.').map(|(n, _)| n).unwrap_or(base);
    let stem: String = without_ext
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if !stem.chars().any(|c| c.is_alphanumeric()) {
        "image".to_string()
    } else {
        stem
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
        0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78,
        0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92,
        0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn generate_timestamp_unique_within_same_millisecond() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..1000 {
            assert!(seen.insert(generate_timestamp()));
        }
    }

    #[test]
    fn sanitize_name_stem_neutralizes_traversal() {
        assert_eq!(sanitize_name_stem("../../evil"), "evil");
        assert_eq!(sanitize_name_stem("a/b/c.png"), "c");
        assert_eq!(sanitize_name_stem("..\\..\\evil.png"), "evil");
        assert_eq!(sanitize_name_stem("my photo (1).jpeg"), "my_photo__1_");
        assert_eq!(sanitize_name_stem("..."), "image");
    }

    #[test]
    fn normalize_rejects_invalid_base64() {
        assert!(matches!(normalize("!!!not base64!!!", None), Err(Error::InvalidImage)));
    }

    #[test]
    fn one_normalized_value_drives_local_base64_and_remote() {
        // 一个归一化值同时喂给三种模式：本地磁盘 / data URI / 远程上传。
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, PNG);
        let img = normalize(&format!("data:image/png;base64,{b64}"), Some("../../evil.png")).unwrap();
        assert_eq!(img.mime, "image/png");
        assert!(img.file_name.starts_with("evil_"));
        assert!(img.file_name.ends_with(".png"));

        // local-disk 适配器
        let dir = std::env::temp_dir().join(format!("markpure-ingest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let saved = save_local(&img, dir.to_str().unwrap()).unwrap();
        assert_eq!(std::fs::read(&saved.path).unwrap(), PNG);
        assert!(!saved.path.contains(".."));

        // data-URI 适配器
        let uri = to_data_uri(&img);
        assert!(uri.starts_with("data:image/png;base64,"));
        let decoded = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            uri.split(',').nth(1).unwrap(),
        )
        .unwrap();
        assert_eq!(decoded, PNG);

        // 远程上传适配器（multipart 体来自同一个归一化值）
        let body = build_multipart(&img, "BOUND");
        assert!(body.starts_with(b"--BOUND\r\n"));
        assert!(body.windows(img.file_name.len()).any(|w| w == img.file_name.as_bytes()));
        assert!(body.windows(b"Content-Type: image/png".len()).any(|w| w == b"Content-Type: image/png"));
        assert!(body.ends_with(b"\r\n--BOUND--\r\n"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
