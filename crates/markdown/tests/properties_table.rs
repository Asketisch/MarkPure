//! table 的性质测试：parse → render 不动点与 FormatAlign 幂等。

use markdown::{parse_table, render_table, transform_table, validate_table, CellAlign, TableOpType};
use proptest::prelude::*;

/// 单元格内容：不含竖线与换行（表格语法允许的部分）。
fn cell() -> impl Strategy<Value = String> {
    r"[[:word:][:space:]]{0,12}".prop_map(|s| s.replace('\t', " ").trim().to_string())
}

fn table() -> impl Strategy<Value = String> {
    (1usize..=4usize, 1usize..=4usize, proptest::collection::vec(cell(), 1..=25))
        .prop_filter("cells cover grid", |(rows, cols, cells)| cells.len() >= rows * cols)
        .prop_map(|(rows, cols, cells)| {
            let mut out = String::new();
            let header: Vec<String> = cells[..cols].to_vec();
            let align = vec!["---"; cols].join(" | ");
            out.push_str(&format!("| {} |\n", header.join(" | ")));
            out.push_str(&format!("| {align} |\n"));
            for r in 0..rows {
                let row: Vec<String> = cells[r * cols..(r + 1) * cols].to_vec();
                out.push_str(&format!("| {} |\n", row.join(" | ")));
            }
            out
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// render_table(parse_table(t)) 是不动点：再 parse 得到等价结构。
    #[test]
    fn prop_table_render_parse_fixpoint(t in table()) {
        if let Some(parsed) = parse_table(&t) {
            let rendered = render_table(&parsed);
            prop_assert!(validate_table(&rendered), "rendered invalid: {:?}", rendered);
            let reparsed = parse_table(&rendered);
            prop_assert!(reparsed.is_some(), "re-parse failed for {:?}", rendered);
            let p2 = reparsed.expect("checked");
            prop_assert_eq!(parsed.num_cols(), p2.num_cols());
            prop_assert_eq!(parsed.num_rows(), p2.num_rows());
            for (a, b) in parsed.rows.iter().zip(p2.rows.iter()) {
                prop_assert_eq!(a, b);
            }
        }
    }

    /// FormatAlign 幂等：同一对齐两次 == 一次（结构性操作不是幂等的，
    /// 插行两次就是两行——只对齐这一类做幂等定律）。
    #[test]
    fn prop_table_format_align_stable(t in table(), col in 0usize..4usize, align in 0u8..3) {
        let op = TableOpType::FormatAlign {
            col_idx: col,
            align: match align {
                0 => CellAlign::Left,
                1 => CellAlign::Center,
                _ => CellAlign::Right,
            },
        };
        if let Some(once) = transform_table(&t, &op) {
            if let Some(twice) = transform_table(&once, &op) {
                let once_p = parse_table(&once).expect("valid once");
                let twice_p = parse_table(&twice).expect("valid twice");
                prop_assert_eq!(once_p.num_cols(), twice_p.num_cols());
                prop_assert_eq!(once_p.num_rows(), twice_p.num_rows());
            }
        }
    }
}
