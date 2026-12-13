//! 表格的源码几何：一行里的分隔符、光标所在的单元格、把光标放进某一格，
//! 以及表格工具栏的增删行列。
//!
//! 工具栏与 Tab / Shift+Tab 的格间跳转共用这一套坐标，两处对「第几行、第几列、
//! 格子从哪里开始」的理解因此一致：行号把表头算作第 0 行、分隔行（`| --- |`）
//! 不占号；列下标按本行未转义的 `|` 数。

use markdown::ast::MdBlock;
use markdown::{TableOpType, parse_table, render_table};
use mt_core::selection::Selection;
use mt_core::Document;

use crate::session::TabSession;

/// 表格里的一个单元格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableCell {
    /// 表格块的序号（`TabSession::parsed` 的下标）。
    pub block: usize,
    /// 行号：表头是 0，第一个数据行是 1。
    pub row: usize,
    /// 列下标，从 0 起。
    pub col: usize,
}

/// 一行里分隔符的字符位置。转义的 `\|` 是单元格内容，不切分单元格。
pub(crate) fn pipes_of(doc: &Document, line: usize) -> Vec<usize> {
    let start = doc.line_to_char(line);
    let text = doc.line_text(line);
    let mut pipes = Vec::new();
    let mut chars = text.chars().enumerate();
    while let Some((col, c)) = chars.next() {
        match c {
            // 转义序列（`\|`、`\\`）整体跳过。
            '\\' => {
                chars.next();
            }
            '|' => pipes.push(start + col),
            _ => {}
        }
    }
    pipes
}

/// 位置 `pos` 所在的单元格下标：它左边有几个分隔符。停在行尾闭合竖线上算最后
/// 一格；已经越过闭合竖线（行尾）或这一行没有分隔符时不在任何单元格里。
pub(crate) fn cell_index(pipes: &[usize], pos: usize) -> Option<usize> {
    let last = *pipes.last()?;
    if pos > last {
        return None;
    }
    let inner = pipes.len() - 1;
    let before = pipes.iter().take(inner).filter(|&&p| p < pos).count();
    Some(before.max(1) - 1)
}

/// 分隔符后面那一格的内容起点：有内容时跳过竖线与其后的空格；整格只有空白时
/// 停在空白里——三格及以上空白（`|   |`）落在第二格之前，打一个字正好左右各留
/// 一格（`| 新  |`），列宽不变；更窄的空格落在第一格上，不贴到右边的竖线。
pub(crate) fn cell_content_start(doc: &Document, line: usize, pipe: usize) -> usize {
    let skip = pipe + 1 - doc.line_to_char(line);
    let rest: String = doc.line_text(line).chars().skip(skip).collect();
    let rest = rest.trim_end_matches(['\r', '\n']);
    let spaces = rest.chars().take_while(|c| c.is_whitespace()).count();
    let blank = rest.chars().nth(spaces).is_none_or(|c| c == '|');
    let skipped = match (blank, spaces) {
        (true, 3..) => 1,
        (true, _) => 0,
        (false, _) => spaces,
    };
    pipe + 1 + skipped
}

/// 表格块里第 `row` 行第 `col` 列那一格的内容起点。`table_start` 是表格块首字节
/// （表头行的行首）。
pub(crate) fn cell_caret(doc: &Document, table_start: usize, row: usize, col: usize) -> Option<usize> {
    let first = doc.byte_to_line(table_start);
    // 表头是块的第 0 行，分隔行占第 1 行，数据行从第 2 行起。
    let line = first + if row == 0 { 0 } else { row + 1 };
    let pipe = *pipes_of(doc, line).get(col)?;
    Some(cell_content_start(doc, line, pipe))
}

/// 光标所在的表格单元格；不在表格单元格里返回 `None`（分隔行上、表格之外，或
/// 解析结果落后于文档）。
pub fn table_cell_at(tab: &TabSession, pos: usize) -> Option<TableCell> {
    let doc = &tab.document;
    // 解析结果落后于文档时不猜：下一次提交快照后恢复。
    if tab.parsed.len_bytes != doc.len_bytes() {
        return None;
    }
    let byte = doc.char_to_byte(pos.min(doc.len_chars()));
    let idx = tab.parsed.ranges.partition_point(|r| r.start <= byte).checked_sub(1)?;
    if byte > tab.parsed.ranges[idx].end || !matches!(tab.parsed.blocks.get(idx), Some(MdBlock::Table { .. })) {
        return None;
    }
    let first = doc.byte_to_line(tab.parsed.ranges[idx].start);
    let line = doc.byte_to_line(byte);
    let nth = line.checked_sub(first)?;
    // 块的第 1 行是分隔行，不是可以放光标的行；行号超出表格行数同理（光标落在
    // 表格范围尾部、紧挨着的下一块开头）。
    if nth == 1 || !doc.line_text(line).trim_start().starts_with('|') {
        return None;
    }
    // 行号扣掉分隔行：表头 0，数据行从 1 起。
    let row = nth.saturating_sub(1);
    let col = cell_index(&pipes_of(doc, line), pos)?;
    Some(TableCell { block: idx, row, col })
}

/// 在空白单元格的起始处（竖线之后、全是占位空白的格子）打字时让过一格空白：
/// `|‸  |` 打一个字得到 `| 新 |`——字不贴着竖线，列宽也不变。返回让过之后的位置；
/// 不在空白单元格起始处返回 `None`。
pub(crate) fn skip_cell_placeholder(doc: &Document, head: usize) -> Option<usize> {
    let line = doc.char_to_line(head);
    if !doc.line_text(line).trim_start().starts_with('|') || head == 0 || doc.rope().char(head - 1) != '|' {
        return None;
    }
    let rest: String = doc.rope().slice(head..doc.len_chars()).chars().take_while(|c| *c != '\n' && *c != '\r').collect();
    // 竖线之后至少一格空白，再往后就到右边的竖线（或行尾）：整格都是占位空白。
    let blank = rest.starts_with(' ') || rest.starts_with('\t');
    let only_placeholder = rest.chars().find(|c| *c != ' ' && *c != '\t').is_none_or(|c| c == '|');
    (blank && only_placeholder).then_some(head + 1)
}

/// 表格工具栏的四个操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableTool {
    AddRow,
    AddColumn,
    DeleteRow,
    DeleteColumn,
}

/// 表格工具栏的操作落到源码，作用在单元格 `cell` 上。表格的字节范围按块序号在
/// 当前文档里重新解析——工具栏记下的范围是某一刻的，之后在单元格里打过字、或
/// 上一次增删行列已经改了表格长度，沿用旧范围会切到半张表再写回去。
///
/// 表头不是数据行：在表头上「+行」插到第一个数据行之前，「−行」不做任何事。
///
/// 光标跟着操作走：加行 / 加列之后落进新行 / 新列（接着就能往里打字，再点一次
/// 「−」正好撤掉）；删掉之后停在同一下标的行 / 列，已经是最后一个就退到上一个。
/// 所以工具栏始终对着光标所在的那一格，连续点击不会错位。
pub fn apply_table_tool(tab: &mut TabSession, cell: TableCell, tool: TableTool, ts_ms: u64) -> bool {
    tab.ensure_parsed();
    let Some(range) = tab.parsed.ranges.get(cell.block).cloned() else {
        return false;
    };
    let data_row = cell.row.checked_sub(1);
    let op = match (tool, data_row) {
        (TableTool::AddRow, Some(k)) => TableOpType::InsertRowAfter { row_idx: k },
        (TableTool::AddRow, None) => TableOpType::InsertRowBefore { row_idx: 0 },
        (TableTool::DeleteRow, Some(k)) => TableOpType::DeleteRow { row_idx: k },
        (TableTool::DeleteRow, None) => return false,
        (TableTool::AddColumn, _) => TableOpType::InsertColumnAfter { col_idx: cell.col },
        (TableTool::DeleteColumn, _) => TableOpType::DeleteColumn { col_idx: cell.col },
    };
    let Some((data_rows, cols)) = table_op(tab, range.clone(), &op) else {
        return false;
    };
    let (row, col) = match tool {
        TableTool::AddRow => (cell.row + 1, cell.col),
        TableTool::AddColumn => (cell.row, cell.col + 1),
        TableTool::DeleteRow => (cell.row.min(data_rows), cell.col),
        TableTool::DeleteColumn => (cell.row, cell.col),
    };
    if let Some(caret) = cell_caret(&tab.document, range.start, row, col.min(cols.saturating_sub(1))) {
        tab.selection = Selection::single(caret);
    }
    tab.commit_snapshot(ts_ms);
    true
}

/// 解析表格、施加操作、把结果写回文档（不提交快照）。返回操作后的数据行数与列数；
/// 表格解析不了或操作越界（结构不变）时返回 `None`，文档保持原样。
pub(crate) fn table_op(tab: &mut TabSession, range: std::ops::Range<usize>, op: &TableOpType) -> Option<(usize, usize)> {
    let c0 = tab.document.byte_to_char(range.start);
    let c1 = tab.document.byte_to_char(range.end);
    let slice = tab.document.rope().slice(c0..c1).to_string();
    let mut table = parse_table(&slice)?;
    let before = render_table(&table);
    if !table.apply(op) {
        return None;
    }
    let updated = render_table(&table);
    // 越界的操作（删已被删掉的列）结构不变：不重写文档，也不留一条「撤销了
    // 却什么都没变」的记录。
    if updated == before {
        return None;
    }
    // 表格块的原文以换行结尾，渲染结果不带：把块内结尾处的换行补回去，否则每
    // 操作一次就吃掉表格后面的一个换行。回归：「+列」之后表格与下一段之间的
    // 空行消失。
    let trailing = slice.len() - slice.trim_end_matches('\n').len();
    tab.document.replace(c0, c1, &format!("{updated}{}", "\n".repeat(trailing)));
    Some((table.rows.len(), table.num_cols()))
}

#[cfg(test)]
mod tests;
