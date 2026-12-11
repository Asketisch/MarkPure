use mt_core::document::{Document, Encoding as DocEncoding, LineEnding};
use mt_core::error::{Error, Result};
use std::path::{Path, PathBuf};
use tokio::io::AsyncReadExt;

/// UTF-8 BOM 的字节序列。
const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// 文件的存储格式：编码 + 行尾风格。
///
/// 前端传给 Rust 的内容永远是 UTF-8 + LF（ProseMirror 内部规范化）。
/// 若保存时不参考目标文件，打开 GBK / CRLF / 带 BOM 的文档保存后
/// 会被静默改写——用户看到的是"我明明没动编码，文件怎么变样了"。
/// 磁盘上的文件才是它自己格式的事实来源，因此保存前必须探测。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFormat {
    pub encoding: DocEncoding,
    pub line_ending: LineEnding,
}

impl Default for FileFormat {
    fn default() -> Self {
        Self {
            encoding: DocEncoding::Utf8,
            line_ending: LineEnding::Lf,
        }
    }
}

impl FileFormat {
    /// 由编码标签与行尾标签构造（IPC 传参用）。
    pub fn from_labels(encoding: Option<&str>, line_ending: Option<&str>) -> Self {
        Self {
            encoding: encoding.map(DocEncoding::from_label).unwrap_or(DocEncoding::Utf8),
            line_ending: line_ending.map(LineEnding::from_label).unwrap_or(LineEnding::Lf),
        }
    }
}

/// 校验文件名是否包含路径穿越成分。
/// 拒绝包含 `..`、路径分隔符或空字节的名称。
pub fn validate_file_name(name: &str) -> std::result::Result<(), String> {
    if name.is_empty() {
        return Err("file name is empty".into());
    }
    if name.contains("..") {
        return Err(format!("invalid file name: '{}' contains '..'", name));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!("invalid file name: '{}' contains path separator", name));
    }
    if name.contains('\0') {
        return Err("invalid file name: contains null byte".into());
    }
    Ok(())
}

/// 深模块：`bytes ↔ Document` 的双向转换。
///
/// seam 只有三个入口：`decode`（字节→文档）、`encode`（文档→字节）、
/// `detect_format`（纯字节→存储格式）。藏在 seam 之后的实现：
/// chardetng/encoding_rs 编码探测、BOM 剥离与还原、编码标签等价映射、
/// 行尾（统一交给 `Document` 的单一实现）、以及无法编码时的拒绝。
/// 同步/异步磁盘适配器只做 I/O，字节转换一律经过这里。
mod codec {
    use super::*;
    use chardetng::EncodingDetector;
    use encoding_rs::Encoding;

    /// 字节 → 文档：探测编码与 BOM，行尾与 LF 归一化交给 `Document`
    /// 的单一实现（`from_content` 内部调用 `LineEnding::detect`）。
    pub(super) fn decode(raw: &[u8], path: Option<PathBuf>) -> Result<Document> {
        let (text, encoding) = detect_and_decode(raw)?;
        Ok(Document::from_content(&text, path, encoding))
    }

    /// 文档 → 字节：BOM 还原、非 UTF-8 重编码、无法表示的字符直接拒绝。
    /// 行尾由 `Document::text()` 按自身风格还原，此处不重复处理。
    pub(super) fn encode(document: &Document) -> Result<Vec<u8>> {
        let content = document.text();
        let encoding = document.encoding();
        if encoding.is_utf8() {
            if encoding == DocEncoding::Utf8Bom {
                let mut bytes = Vec::with_capacity(UTF8_BOM.len() + content.len());
                bytes.extend_from_slice(&UTF8_BOM);
                bytes.extend_from_slice(content.as_bytes());
                Ok(bytes)
            } else {
                Ok(content.into_bytes())
            }
        } else {
            let label = encoding.label();
            let enc = Encoding::for_label(label.as_bytes())
                .ok_or_else(|| Error::Encoding(format!("Unknown encoding: {label}")))?;
            let (encoded, _used, had_errors) = enc.encode(&content);
            if had_errors {
                return Err(Error::Encoding(format!(
                    "Document contains characters that {label} cannot represent; saving would lose content — save as UTF-8 instead",
                )));
            }
            Ok(encoded.into_owned())
        }
    }

    /// 纯字节 → 存储格式：复用 `decode`，不再重复探测行尾。
    pub(super) fn detect_format(raw: &[u8]) -> FileFormat {
        match decode(raw, None) {
            Ok(doc) => FileFormat {
                encoding: doc.encoding(),
                line_ending: doc.line_ending(),
            },
            // `decode` 的编码解码不会产生错误；保留兜底以维持旧语义。
            Err(_) => FileFormat::default(),
        }
    }

    /// 编码探测 + BOM 剥离/标记。`encoding_rs::decode` 会自动剥掉前导
    /// BOM，但写回时需要知道它是否存在，因此从**原始字节**判断。
    fn detect_and_decode(raw: &[u8]) -> Result<(String, DocEncoding)> {
        let mut detector = EncodingDetector::new();
        detector.feed(raw, true);
        let encoding = detector.guess(None, true);
        let (text, _used, _err) = encoding.decode(raw);
        let mut text = text.into_owned();
        let mut doc_encoding = encoding_to_doc(encoding);

        // 少数编码的 `decode` 不会剥 BOM，手动兜底。
        if text.starts_with('\u{feff}') {
            text = text[3..].to_string();
        }
        if raw.starts_with(&UTF8_BOM) && doc_encoding == DocEncoding::Utf8 {
            doc_encoding = DocEncoding::Utf8Bom;
        }

        Ok((text, doc_encoding))
    }

    /// 编码标签等价映射：只映射**完全等价**的编码。EUC-JP 与 Shift_JIS、
    /// EUC-TW 与 Big5 并不等价——混为一谈会让文件保存后变成乱码。
    /// 其余编码走 `Other`，由 `encoding_rs` 按原始名称写回。
    fn encoding_to_doc(enc: &'static Encoding) -> DocEncoding {
        match enc.name() {
            "UTF-8" => DocEncoding::Utf8,
            "GBK" => DocEncoding::Gbk,
            "Shift_JIS" => DocEncoding::ShiftJis,
            "Big5" => DocEncoding::Big5,
            other => DocEncoding::Other(other.to_string()),
        }
    }
}

/// 同步读取文件并自动检测编码与行尾。
pub fn read_file_sync(path: &Path) -> Result<Document> {
    let raw = std::fs::read(path).map_err(Error::Io)?;
    codec::decode(&raw, Some(path.to_path_buf()))
}

/// 读取文件并自动检测编码（异步磁盘适配器）。
pub async fn read_file(path: &Path) -> Result<Document> {
    let mut file = tokio::fs::File::open(path).await.map_err(Error::Io)?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).await.map_err(Error::Io)?;
    codec::decode(&raw, Some(path.to_path_buf()))
}

/// 探测已存在文件的存储格式（编码 + 行尾）。
///
/// 文件不存在或读不出来时返回 `None`——调用方据此回退到默认格式，
/// 而不是把"读不到"当成错误：保存一个新文件时目标本来就不存在。
/// 这里读**整个**文件而非头部，避免多字节序列出现在文件后半时误判。
pub async fn detect_format(path: &Path) -> Option<FileFormat> {
    let raw = tokio::fs::read(path).await.ok()?;
    Some(codec::detect_format(&raw))
}

/// 从原始字节探测存储格式（纯函数）。
pub fn detect_format_from_bytes(raw: &[u8]) -> FileFormat {
    codec::detect_format(raw)
}

/// 将文档同步写入文件（原子写并保留原编码与行尾）。
pub fn write_file_sync(document: &Document, path: &Path) -> Result<()> {
    let bytes = codec::encode(document)?;
    mt_core::atomic::atomic_write_bytes(path, &bytes).map_err(Error::Io)
}

/// 将文档写入文件（异步适配器，转换仍走同一 seam）。
pub async fn write_file(document: &Document, path: &Path) -> Result<()> {
    write_file_sync(document, path)
}

// 文件的增删改查操作

/// 创建新的空文件。若文件已存在则报错——绝不能截断已有内容。
pub async fn create_file(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            tokio::fs::create_dir_all(parent).await.map_err(Error::Io)?;
        }
    }
    tokio::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .await
        .map(|_| ())
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Error::Other(format!("file already exists: {}", path.display()))
            } else {
                Error::Io(e)
            }
        })
}

/// 创建新目录
pub async fn create_directory(path: &Path) -> Result<()> {
    tokio::fs::create_dir_all(path).await.map_err(Error::Io)
}

/// 删除文件或目录
pub async fn delete_file(path: &Path) -> Result<()> {
    if path.is_dir() {
        tokio::fs::remove_dir_all(path).await.map_err(Error::Io)
    } else {
        tokio::fs::remove_file(path).await.map_err(Error::Io)
    }
}

/// 重命名文件或目录，返回新的路径。
pub async fn rename_file(old_path: &Path, new_name: &str) -> Result<PathBuf> {
    validate_file_name(new_name).map_err(Error::Other)?;

    let new_path = old_path.parent().map(|p| p.join(new_name)).ok_or_else(|| {
        Error::Io(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid path"))
    })?;
    let parent = old_path.parent().ok_or_else(|| {
        Error::Io(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid path"))
    })?;
    if !new_path.starts_with(parent) {
        return Err(Error::Other("rename escapes parent directory".into()));
    }
    if new_path.exists() {
        return Err(Error::Other(format!(
            "target already exists: {}",
            new_path.display()
        )));
    }

    tokio::fs::rename(old_path, &new_path).await.map_err(Error::Io)?;
    Ok(new_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_read_utf8_file() {
        let content = "# Hello World\n\nThis is a test.\n";
        let dir = std::env::temp_dir().join("markpure-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test_utf8.md");
        std::fs::write(&path, content.as_bytes()).unwrap();

        let doc = read_file(&path).await.unwrap();
        assert_eq!(doc.text_normalized(), content);
        assert_eq!(doc.file_name(), "test_utf8.md");
        assert!(!doc.is_dirty());
    }

    #[tokio::test]
    async fn test_write_and_read_roundtrip() {
        let dir = std::env::temp_dir().join("markpure-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test_roundtrip.md");

        let mut doc = Document::from_content("# Test\n\nHello world\n", None, DocEncoding::Utf8);
        doc.set_path(path.clone());

        write_file(&doc, &path).await.unwrap();
        let loaded = read_file(&path).await.unwrap();
        assert_eq!(loaded.text_normalized(), doc.text_normalized());
    }

    #[tokio::test]
    async fn test_write_rejects_unencodable_chars() {
        // GBK 无法表示 emoji——旧实现静默写成 `?`（数据丢失）。
        // 现在必须报错且不落盘。
        let dir = std::env::temp_dir().join("markpure-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test_unencodable.md");
        std::fs::remove_file(&path).ok();

        let doc = Document::from_content("你好 🎉", None, DocEncoding::Gbk);
        let res = write_file(&doc, &path).await;
        assert!(res.is_err());
        assert!(!path.exists());
    }

    // ---------- 存储格式保真（编码 / 行尾 / BOM） ----------

    fn tmp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("markpure-test");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn detect_format_recognises_utf8_bom_and_crlf() {
        let mut raw = UTF8_BOM.to_vec();
        raw.extend_from_slice(b"# Title\r\n\r\nbody\r\n");
        let fmt = detect_format_from_bytes(&raw);
        assert_eq!(fmt.encoding, DocEncoding::Utf8Bom);
        assert_eq!(fmt.line_ending, LineEnding::Crlf);
    }

    #[test]
    fn detect_format_recognises_plain_utf8_lf() {
        let fmt = detect_format_from_bytes(b"# Title\n\nbody\n");
        assert_eq!(fmt.encoding, DocEncoding::Utf8);
        assert_eq!(fmt.line_ending, LineEnding::Lf);
    }

    #[tokio::test]
    async fn bom_is_preserved_across_read_write() {
        let path = tmp_path("test_bom.md");
        let mut raw = UTF8_BOM.to_vec();
        raw.extend_from_slice("# 标题\n\n正文\n".as_bytes());
        std::fs::write(&path, &raw).unwrap();

        let doc = read_file(&path).await.unwrap();
        assert_eq!(doc.encoding(), DocEncoding::Utf8Bom);
        assert_eq!(doc.text_normalized(), "# 标题\n\n正文\n");

        write_file(&doc, &path).await.unwrap();
        let after = std::fs::read(&path).unwrap();
        assert!(after.starts_with(&UTF8_BOM), "BOM must survive a save");
        assert_eq!(after, raw, "save must be byte-identical");
    }

    #[tokio::test]
    async fn crlf_is_preserved_across_read_write() {
        let path = tmp_path("test_crlf.md");
        let raw = b"# Title\r\n\r\nbody\r\n";
        std::fs::write(&path, raw).unwrap();

        let doc = read_file(&path).await.unwrap();
        assert_eq!(doc.line_ending(), LineEnding::Crlf);
        assert_eq!(doc.text_normalized(), "# Title\n\nbody\n");

        write_file(&doc, &path).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), raw, "CRLF must survive a save");
    }

    #[tokio::test]
    async fn gbk_roundtrip_keeps_bytes() {
        let path = tmp_path("test_gbk.md");
        let raw: Vec<u8> = vec![0xD6, 0xD0, 0xCE, 0xC4, 0xB1, 0xEA, 0xCC, 0xE2, 0x0A];
        std::fs::write(&path, &raw).unwrap();

        let doc = read_file(&path).await.unwrap();
        assert_eq!(doc.encoding(), DocEncoding::Gbk);
        assert_eq!(doc.text_normalized(), "中文标题\n");

        write_file(&doc, &path).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), raw, "GBK bytes must survive");
    }

    #[tokio::test]
    async fn detect_format_returns_none_for_missing_file() {
        let path = tmp_path("test_missing_never_created.md");
        std::fs::remove_file(&path).ok();
        assert!(detect_format(&path).await.is_none());
    }

    #[test]
    fn euc_jp_is_not_mislabelled_as_shift_jis() {
        // 直接在 seam 上断言：decode 必须把 EUC-JP 归到 `Other("EUC-JP")`，
        // 而不是错误地等价成 Shift_JIS（早期版本会这样乱码）。
        let doc = codec::decode(&[0xA4, 0xA2, 0xA4, 0xA4], None).unwrap();
        assert!(matches!(doc.encoding(), DocEncoding::Other(ref s) if s == "EUC-JP"));
        assert!(!doc.text_normalized().is_empty());
    }
}
