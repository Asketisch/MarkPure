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

    /// 任意字节流：read → write → read 后，检测到的格式不变。
    #[test]
    fn prop_encoding_roundtrip_stable(data in arbitrary_bytes()) {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("f.md");
        std::fs::write(&path, &data).expect("seed");
        let doc = read_file_sync(&path).expect("read");
        let (enc_b, eol_b) = (doc.encoding(), doc.line_ending());
        write_file_sync(&doc, &path).expect("write");
        let doc2 = read_file_sync(&path).expect("read again");
        // 编码与换行在读写往返后保持。
        prop_assert_eq!(enc_b, doc2.encoding());
        prop_assert_eq!(eol_b, doc2.line_ending());
    }
}