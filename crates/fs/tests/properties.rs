//! fs 编解码的性质测试：read → write 保持检测到的格式（编码 + 换行）。
//! 用带种子的伪随机字节串模拟各种编码内容。

use fs::{read_file_sync, write_file_sync};
use proptest::prelude::*;
use tempfile::tempdir;

/// 生成「某编码的文本字节」：从各编码的字库采样，再按对应编码编码。
/// 这里无法在测试里方便调用系统编码器，改用**已检测格式的往返保持**：
/// 任意字节输入，read 后 write，再 read，格式不变。
fn arbitrary_bytes() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..256).prop_filter("not empty", |b| !b.is_empty())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// 任意字节流 read → write：要么写回成功且检测到的格式不变；要么写入被拒绝
    /// ——此时磁盘上的文件必须原封不动。
    ///
    /// 不能假设「读得出来就写得回去」：探测编码后的解码可能是有损的（非法字节
    /// 序列变成 U+FFFD，或落在该编码编码不回去的码位），写回会被刻意拒绝并提示
    /// 另存为 UTF-8。旧版断言 `write` 必须成功，对这类输入是随机失败。
    #[test]
    fn prop_encoding_roundtrip_stable(data in arbitrary_bytes()) {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("f.md");
        std::fs::write(&path, &data).expect("seed");
        let doc = read_file_sync(&path).expect("read");
        let (enc_b, eol_b) = (doc.encoding(), doc.line_ending());
        match write_file_sync(&doc, &path) {
            Ok(()) => {
                let doc2 = read_file_sync(&path).expect("read again");
                // 编码与换行在读写往返后保持。
                prop_assert_eq!(enc_b, doc2.encoding());
                prop_assert_eq!(eol_b, doc2.line_ending());
            }
            Err(mt_core::error::Error::Encoding(msg)) => {
                // 被拒绝的写入不得损坏文件：编码先于落盘，磁盘内容逐字节不变。
                let after = std::fs::read(&path).expect("file still readable");
                prop_assert_eq!(after, data);
                prop_assert!(msg.contains("cannot represent"), "拒绝原因应是编码无法表示: {msg}");
            }
            Err(other) => prop_assert!(false, "unexpected write error: {other}"),
        }
    }
}

/// 有损解码的最小反例（proptest 历史随机失败的收缩结果，钉成确定性用例）：
/// `87 40 91 40` 被探测为 Big5，解码出的字符 Big5 自己编码不回去。
#[test]
fn lossy_big5_decode_is_refused_without_touching_the_file() {
    let data = [0x87u8, 0x40, 0x91, 0x40];
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("f.md");
    std::fs::write(&path, data).expect("seed");
    let doc = read_file_sync(&path).expect("read");
    assert_eq!(doc.encoding(), mt_core::document::Encoding::Big5);
    let err = write_file_sync(&doc, &path).expect_err("有损解码的 Big5 文件不应被静默写回");
    assert!(matches!(err, mt_core::error::Error::Encoding(_)), "unexpected error: {err}");
    assert_eq!(std::fs::read(&path).expect("read back"), data, "被拒绝的写入不得改动文件");
}
