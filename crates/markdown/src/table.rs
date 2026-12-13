//! Markdown 表格的唯一 seam。
//!
//! 解析、序列化与 `\|` 转义不变量全部由本模块拥有：单元格字面量里
//! 的 `|` 序列化为 `\|`，解析时还原。AST 读取器消费同一份结构，
//! `transform_table` 只是「解析 → 操作 → 渲染」三层薄调用。

use serde::{Deserialize, Serialize};

/// 表格对齐方式选项
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[derive(Default)]
pub enum CellAlign {
    Left,
    Center,
    Right,
    #[default]
    None,
}

impl From<char> for CellAlign {
    fn from(c: char) -> Self {
        match c {
            'l' => CellAlign::Left,
            'c' => CellAlign::Center,
            'r' => CellAlign::Right,
            _ => CellAlign::None,
        }
    }
}

impl From<CellAlign> for char {
    fn from(align: CellAlign) -> Self {
        match align {
            CellAlign::Left => 'l',
            CellAlign::Center => 'c',
            CellAlign::Right => 'r',
            CellAlign::None => '-',
        }
    }
}

/// 表示解析后的表格结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableStructure {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub alignments: Vec<CellAlign>,
    pub header_line: usize,   // 表头行的行号
    pub delimiter_line: usize, // 分隔行的行号
}

impl TableStructure {
    pub fn num_cols(&self) -> usize {
        self.headers.len()
    }

    pub fn num_rows(&self) -> usize {
        self.rows.len()
    }

    /// 所有表格操作都在这里完成：到这一步结构已经规范，操作实现
    /// 只关心结构本身，不再触碰 Markdown 文本。
    pub fn apply(&mut self, op: &TableOpType) -> bool {
        // 纵深防御：任何路径上到达这里都保证 alignments 与列数一致，
        // 这样各操作对 `alignments` 的取下标都不会越界。
        let cols = self.num_cols();
        self.alignments.resize_with(cols, || CellAlign::None);

        match op {
            TableOpType::InsertRowBefore { row_idx } => {
                let idx = (*row_idx).min(self.rows.len());
                self.rows.insert(idx, vec![String::new(); self.num_cols()]);
            }
            TableOpType::InsertRowAfter { row_idx } => {
                let idx = (*row_idx + 1).min(self.rows.len());
                self.rows.insert(idx, vec![String::new(); self.num_cols()]);
            }
            TableOpType::DeleteRow { row_idx } => {
                if *row_idx < self.rows.len() {
                    self.rows.remove(*row_idx);
                }
            }
            TableOpType::InsertColumnBefore { col_idx } => {
                let idx = (*col_idx).min(self.num_cols());
                self.headers.insert(idx, String::new());
                for row in &mut self.rows {
                    row.insert(idx, String::new());
                }
                self.alignments.insert(idx, CellAlign::None);
            }
            TableOpType::InsertColumnAfter { col_idx } => {
                let idx = (*col_idx + 1).min(self.num_cols());
                self.headers.insert(idx, String::new());
                for row in &mut self.rows {
                    row.insert(idx, String::new());
                }
                self.alignments.insert(idx, CellAlign::None);
            }
            TableOpType::DeleteColumn { col_idx } => {
                // 表格至少留一列：删光之后只剩竖线，不再是表格。
                if *col_idx < self.num_cols() && self.num_cols() > 1 {
                    self.headers.remove(*col_idx);
                    for row in &mut self.rows {
                        row.remove(*col_idx);
                    }
                    self.alignments.remove(*col_idx);
                }
            }
            TableOpType::MoveRow { from, to } => {
                if *from < self.rows.len() && *to < self.rows.len() && *from != *to {
                    let row = self.rows.remove(*from);
                    self.rows.insert(*to, row);
                }
            }
            TableOpType::MoveColumn { from, to } => {
                if *from < self.num_cols() && *to < self.num_cols() && *from != *to {
                    let header = self.headers.remove(*from);
                    self.headers.insert(*to, header);
                    for row in &mut self.rows {
                        let cell = row.remove(*from);
                        row.insert(*to, cell);
                    }
                    let align = self.alignments.remove(*from);
                    self.alignments.insert(*to, align);
                }
            }
            TableOpType::FormatAlign { col_idx, align } => {
                if *col_idx < self.num_cols() {
                    self.alignments[*col_idx] = *align;
                }
            }
            TableOpType::DeleteTable => return false,
        }
        true
    }
}

/// 表格操作类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TableOpType {
    InsertRowBefore { row_idx: usize },
    InsertRowAfter { row_idx: usize },
    DeleteRow { row_idx: usize },
    InsertColumnBefore { col_idx: usize },
    InsertColumnAfter { col_idx: usize },
    DeleteColumn { col_idx: usize },
    MoveRow { from: usize, to: usize },
    MoveColumn { from: usize, to: usize },
    FormatAlign { col_idx: usize, align: CellAlign },
    DeleteTable,
}

/// 把单元格字面量转义为表格源码。反斜杠与竖线成对处理，
/// 保证 parse(render(cell)) == cell。
fn escape_cell(cell: &str) -> String {
    cell.replace('\\', "\\\\").replace('|', "\\|")
}

/// 把表格源码里的单元格还原为字面量。只有 `\\` 与 `\|` 是转义，
/// 其它反斜杠原样保留。
fn unescape_cell(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let mut chars = cell.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some(next @ ('\\' | '|')) => out.push(next),
                Some(next) => {
                    out.push('\\');
                    out.push(next);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// 切分单行表格为单元格。转义的 `\|` 与 `\\` 不会切成新列。
pub(crate) fn split_table_row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') {
        return None;
    }

    let mut cells: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut ended_with_delimiter = false;
    let mut chars = trimmed[1..].chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                current.push('\\');
                if matches!(chars.peek(), Some('|' | '\\')) {
                    current.push(chars.next().unwrap());
                }
            }
            '|' => {
                cells.push(current.clone());
                current.clear();
                ended_with_delimiter = true;
            }
            _ => {
                current.push(ch);
                ended_with_delimiter = false;
            }
        }
    }
    if !ended_with_delimiter {
        cells.push(current);
    }

    if cells.is_empty() {
        return None;
    }
    Some(cells.into_iter().map(|c| unescape_cell(c.trim())).collect())
}

/// 把 Markdown 表格解析为结构化表示
pub fn parse_table(table_md: &str) -> Option<TableStructure> {
    let lines: Vec<&str> = table_md.lines().collect();
    if lines.len() < 2 {
        return None;
    }

    let headers = split_table_row(lines[0])?;
    let num_cols = headers.len();

    // 查找分隔行（只包含 -、:、|）。GFM 表格**必须**有分隔行——
    // 没有它，这段文本只是带 `|` 的普通行，不是表格。若把缺分隔行
    // 的文本当表格解析，alignments 会是空 Vec，后续的列操作
    // 都会对空 Vec 取下标而 panic（这些入口均可经 IPC 触达）。
    let mut delimiter_line = 1;
    let mut alignments: Vec<CellAlign> = Vec::new();
    let mut found_delimiter = false;

    for (i, line) in lines.iter().enumerate().skip(1) {
        let trimmed = line.trim();
        if trimmed.starts_with('|')
            && trimmed.chars().all(|c| c == '|' || c == ' ' || c == '-' || c == ':')
        {
            delimiter_line = i;
            alignments = parse_delimiter_row(trimmed, num_cols);
            found_delimiter = true;
            break;
        }
    }
    if !found_delimiter {
        return None;
    }

    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in lines.iter().skip(delimiter_line + 1) {
        if let Some(cells) = split_table_row(line) {
            let mut row = cells;
            while row.len() < num_cols {
                row.push(String::new());
            }
            row.truncate(num_cols);
            rows.push(row);
        }
    }

    Some(TableStructure {
        headers,
        rows,
        alignments,
        header_line: 0,
        delimiter_line,
    })
}

/// 解析分隔行（例如 |---|:---|---:|）以提取对齐方式
fn parse_delimiter_row(line: &str, num_cols: usize) -> Vec<CellAlign> {
    let cells = split_table_row(line).unwrap_or_default();
    let mut alignments: Vec<CellAlign> = Vec::new();
    for cell in cells {
        let first = cell.chars().next().unwrap_or('-');
        let last = cell.chars().last().unwrap_or('-');
        alignments.push(if first == ':' && last == ':' {
            CellAlign::Center
        } else if first == ':' {
            CellAlign::Left
        } else if last == ':' {
            CellAlign::Right
        } else {
            CellAlign::None
        });
    }

    while alignments.len() < num_cols {
        alignments.push(CellAlign::None);
    }
    alignments.truncate(num_cols);
    alignments
}

fn render_row(cells: &[String]) -> String {
    let rendered: Vec<String> = cells.iter().map(|c| escape_cell(c)).collect();
    format!("| {} |\n", rendered.join(" | "))
}

/// 把表格结构渲染回 Markdown。序列化是解析的逆运算。
pub fn render_table(table: &TableStructure) -> String {
    let mut output = render_row(&table.headers);

    output.push('|');
    for (i, align) in table.alignments.iter().enumerate() {
        // 横线数跟表头的字符数（不是字节数）：中文表头一个字三个字节，按字节
        // 数补会把分隔行拉得比表头宽一倍。
        let fill = "-".repeat(3.max(table.headers.get(i).map_or(3, |h| h.chars().count())));
        match align {
            CellAlign::Left => output.push_str(&format!(" :{} |", fill)),
            CellAlign::Center => output.push_str(&format!(" :{}: |", fill)),
            CellAlign::Right => output.push_str(&format!(" {}: |", fill)),
            CellAlign::None => output.push_str(&format!(" {} |", fill)),
        }
    }
    output.push('\n');

    for row in &table.rows {
        output.push_str(&render_row(row));
    }

    output.trim_end_matches('\n').to_string()
}

/// 对表格应用操作并返回新的 Markdown。薄调用方：结构操作与序列化
/// 都由 seam 拥有。
pub fn transform_table(table_md: &str, op: &TableOpType) -> Option<String> {
    let mut table = parse_table(table_md)?;
    if !table.apply(op) {
        return None;
    }
    Some(render_table(&table))
}

/// AST 读取器消费的结构接口：把事件流给出的对齐与源码文本归一为
/// (规范对齐, 列数)。缺分隔行 / 非标准表格时退回事件流的对齐。
pub fn canonical_shape(source: &str, fallback: Vec<CellAlign>) -> (Vec<CellAlign>, usize) {
    match parse_table(source) {
        Some(table) => {
            let cols = table.num_cols();
            (table.alignments, cols)
        }
        None => {
            let cols = fallback.len();
            (fallback, cols)
        }
    }
}

/// 校验表格 Markdown 语法
pub fn validate_table(table_md: &str) -> bool {
    parse_table(table_md).is_some()
}

/// 在 Markdown 文档中查找所有表格
pub fn find_tables(content: &str) -> Vec<(usize, String)> {
    let mut tables: Vec<(usize, String)> = Vec::new();
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        if lines[i].trim().starts_with('|') {
            let table_start = i;
            let mut table_end = i;
            while table_end < lines.len() && lines[table_end].trim().starts_with('|') {
                table_end += 1;
            }

            let table_content = lines[table_start..table_end].join("\n");
            if validate_table(&table_content) {
                tables.push((table_start, table_content));
            }
            i = table_end;
        } else {
            i += 1;
        }
    }

    tables
}

#[cfg(test)]
mod tests;
