//! sourcemap 的性质测试：push/shift_source 之后 source_of ↔ text_of_source
//! 互逆、锚点单调。失败输入持久化到 proptest-regressions/sourcemap.txt。

use markdown::sourcemap::SourceMap;
use proptest::prelude::*;

/// 生成一组「(text_byte, source_byte, len)」锚点；text 与 source 都单调推进，
/// len ≥ 1，模拟 parser 产生的合法序列。
fn anchors() -> impl Strategy<Value = Vec<(usize, usize, usize)>> {
    proptest::collection::vec(
        (
            1usize..=16, // text 增量
            1usize..=24, // source 增量（含跳过的空白/语法字符）
            1usize..=8,  // len
        ),
        1..64,
    )
    .prop_map(|steps| {
        let mut out = Vec::new();
        let (mut t, mut s) = (0usize, 0usize);
        for (dt, ds, len) in steps {
            t += dt;
            s += ds;
            out.push((t, s, len));
            t += len;
            s += len;
        }
        out
    })
}

/// 生成一个位移序列（shift_source 的 delta 可正可负，但推平后不得越过 0）。
fn deltas() -> impl Strategy<Value = Vec<isize>> {
    proptest::collection::vec(-64isize..=64, 0..16)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_sourcemap_roundtrip(anchors in anchors(), probes in proptest::collection::vec(0usize..128, 1..32)) {
        let mut map = SourceMap::default();
        for (t, s, len) in &anchors {
            map.push(*t, *s, *len);
        }
        // 互逆性：text_of_source(source_of(t)) == t，**锚点内部**成立。
        // 锚点之间的间隙（跳过的语法字符）不在映射里，source_of 会回落到
        // 上一锚点末尾——那是设计语义，不属于互逆域。
        let covered: Vec<(usize, usize)> = anchors.iter().map(|(t, _, l)| (*t, t + l)).collect();
        for t in probes {
            if !covered.iter().any(|(a, b)| t >= *a && t < *b) {
                continue;
            }
            if let Some(s) = map.source_of(t) {
                let msg = format!("source_of({t})={s}");
                match map.text_of_source(s) {
                    Some(t2) => prop_assert_eq!(t, t2, "{} maps back to {}", msg, t2),
                    None => panic!("{msg} has no reverse mapping"),
                }
            }
        }
        // 锚点单调：text 与 source 起点都严格递增。
        for w in anchors.windows(2) {
            prop_assert!(w[0].0 < w[1].0 && w[0].1 < w[1].1, "anchors not monotonic: {:?} vs {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn prop_sourcemap_shift_composition(anchors in anchors(), deltas in deltas()) {
        let mut map = SourceMap::default();
        for (t, s, len) in &anchors {
            map.push(*t, *s, *len);
        }
        // 逐锚点模拟 shift_source 的 clamp-at-0 语义：
        // shift_source(delta) 对每个锚点独立 max(0)，多次位移是逐次 clamp 的复合。
        let mut expected: Vec<(u32, isize)> = map
            .anchors()
            .iter()
            .map(|a| (a.text_byte, a.source_byte as isize))
            .collect();
        for d in &deltas {
            for (_, s) in expected.iter_mut() {
                *s = (*s + d).max(0);
            }
            map.shift_source(*d);
        }
        for (text, src) in &expected {
            let a = map
                .anchors()
                .iter()
                .find(|a| a.text_byte == *text)
                .expect("text keys preserved by shift_source");
            prop_assert_eq!((*src).max(0) as u32, a.source_byte, "text {}", text);
        }
    }
}
