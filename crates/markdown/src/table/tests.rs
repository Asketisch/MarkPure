//! 表格 seam 的往返测试：全部断言走 parse → render → parse，
//! 以列数 / 单元格字面量为准，不再依赖渲染片段 contains。

use super::*;

fn round_trip(md: &str) -> TableStructure {
    let table = parse_table(md).expect("initial parse");
    parse_table(&render_table(&table)).expect("round-trip parse")
}

#[test]
fn test_parse_simple_table() {
    let md = r#"| Header 1 | Header 2 |
|----------|----------|
| Cell 1   | Cell 2   |
| Cell 3   | Cell 4   |"#;

    let table = round_trip(md);
    assert_eq!(table.num_cols(), 2);
    assert_eq!(table.num_rows(), 2);
    assert_eq!(table.headers[0], "Header 1");
    assert_eq!(table.headers[1], "Header 2");
    assert_eq!(table.rows[0], vec!["Cell 1", "Cell 2"]);
}

#[test]
fn test_parse_table_with_alignment() {
    let md = r#"| Left | Center | Right |
|:-----|:------:|------:|
| L    | C      | R     |"#;

    let table = round_trip(md);
    assert_eq!(table.num_cols(), 3);
    assert_eq!(table.alignments[0], CellAlign::Left);
    assert_eq!(table.alignments[1], CellAlign::Center);
    assert_eq!(table.alignments[2], CellAlign::Right);
}

#[test]
fn test_insert_row() {
    let md = r#"| A | B |
|---|---|
| 1 | 2 |"#;

    let result = transform_table(md, &TableOpType::InsertRowAfter { row_idx: 0 }).unwrap();
    let table = round_trip(&result);
    assert_eq!(table.num_cols(), 2);
    assert_eq!(table.num_rows(), 2);
    assert_eq!(table.rows[0], vec!["1", "2"]);
    assert_eq!(table.rows[1], vec!["", ""]);
}

#[test]
fn test_insert_column() {
    let md = r#"| A | B |
|---|---|
| 1 | 2 |"#;

    let result = transform_table(md, &TableOpType::InsertColumnAfter { col_idx: 0 }).unwrap();
    let table = round_trip(&result);
    assert_eq!(table.num_cols(), 3);
    assert_eq!(table.headers, vec!["A", "", "B"]);
    assert_eq!(table.rows[0], vec!["1", "", "2"]);
}

#[test]
fn test_delete_column() {
    let md = r#"| A | B | C |
|---|---|---|
| 1 | 2 | 3 |"#;

    let result = transform_table(md, &TableOpType::DeleteColumn { col_idx: 1 }).unwrap();
    let table = round_trip(&result);
    assert_eq!(table.num_cols(), 2);
    assert_eq!(table.headers, vec!["A", "C"]);
    assert_eq!(table.rows[0], vec!["1", "3"]);
}

/// 分隔行的横线数按表头的字符数补：中文表头不会被按字节数拉宽。
#[test]
fn delimiter_fill_counts_characters_not_bytes() {
    let md = "| 头甲 | 乙 |\n| --- | --- |\n| 一 | 二 |";
    let result = transform_table(md, &TableOpType::InsertColumnAfter { col_idx: 0 }).unwrap();
    assert_eq!(result, "| 头甲 |  | 乙 |\n| --- | --- | --- |\n| 一 |  | 二 |");
}

/// 表格至少留一列：只剩一列时「删列」不改结构（调用方据此判定为无效操作）。
#[test]
fn deleting_the_last_column_leaves_the_table_alone() {
    let md = "| A |\n|---|\n| 1 |";
    let result = transform_table(md, &TableOpType::DeleteColumn { col_idx: 0 }).unwrap();
    let table = parse_table(&result).expect("still a table");
    assert_eq!(table.num_cols(), 1);
    assert_eq!(table.headers, vec!["A"]);
    assert_eq!(table.rows[0], vec!["1"]);
}

#[test]
fn test_format_alignment() {
    let md = r#"| A | B |
|---|---|
| 1 | 2 |"#;

    let result = transform_table(
        md,
        &TableOpType::FormatAlign { col_idx: 0, align: CellAlign::Center },
    )
    .unwrap();
    let table = round_trip(&result);
    assert_eq!(table.num_cols(), 2);
    assert_eq!(table.alignments[0], CellAlign::Center);
    assert_eq!(table.alignments[1], CellAlign::None);
}

#[test]
fn test_parse_requires_delimiter_row() {
    // 缺分隔行的「表格」不是 GFM 表格——必须拒绝解析，
    // 否则空 alignments 会让列操作 panic。
    let md = "| A | B |\n| 1 | 2 |";
    assert!(parse_table(md).is_none());
    assert!(!validate_table(md));
    assert!(round_trip_or_none(md).is_none());
}

fn round_trip_or_none(md: &str) -> Option<TableStructure> {
    let table = parse_table(md)?;
    parse_table(&render_table(&table))
}

#[test]
fn test_transform_without_delimiter_is_none_not_panic() {
    let md = "| A | B |\n| 1 | 2 |";
    assert!(transform_table(md, &TableOpType::FormatAlign { col_idx: 0, align: CellAlign::Center }).is_none());
    assert!(transform_table(md, &TableOpType::DeleteColumn { col_idx: 0 }).is_none());
    assert!(transform_table(md, &TableOpType::MoveColumn { from: 0, to: 1 }).is_none());
    assert!(transform_table(md, &TableOpType::InsertColumnAfter { col_idx: 0 }).is_none());
}

#[test]
fn escaped_pipe_stays_one_cell_across_parse_render_parse() {
    let md = "| A \\| B | C |\n|---|---|\n| x \\| y | z |";
    let first = parse_table(md).expect("parse escaped pipe table");
    assert_eq!(first.num_cols(), 2);
    assert_eq!(first.headers[0], "A | B");
    assert_eq!(first.rows[0][0], "x | y");

    let rendered = render_table(&first);
    let second = parse_table(&rendered).expect("reparse rendered table");
    assert_eq!(second.num_cols(), 2);
    assert_eq!(second.headers, vec!["A | B", "C"]);
    assert_eq!(second.rows[0], vec!["x | y", "z"]);
}

#[test]
fn escaped_backslash_and_pipe_round_trip_exactly() {
    let md = r"| a\\b \| c | d |";
    let table = split_table_row(md).expect("split escaped row");
    assert_eq!(table, vec![r"a\b | c", "d"]);
    let rendered = render_row(&table);
    assert_eq!(split_table_row(&rendered), Some(table));
}
