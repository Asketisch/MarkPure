//! 单遍解析用的容器栈与行内目标选取。

use super::super::inline::InlineBuilder;
use super::super::{CalloutKind, ListItemBlock, MdBlock, TableCellContent};
use crate::table::CellAlign;
use std::ops::Range;

pub(super) enum Container {
    Paragraph(InlineBuilder, Range<usize>, bool),
    Heading(u8, Option<String>, InlineBuilder, Range<usize>),
    /// 语言、代码文本、围栏区间、代码体区间（Text 事件的真实范围，
    /// 不含开/闭围栏行——供排版层生成逐 token 光标锚点）。
    Code(Option<String>, String, Range<usize>, Range<usize>),
    BlockQuote(Option<CalloutKind>, Vec<MdBlock>, Range<usize>),
    List(Option<u64>, Vec<ListItemBlock>, Range<usize>),
    ListItem(Option<bool>, Option<usize>, Vec<MdBlock>),
    Table(Vec<CellAlign>, Vec<TableCellContent>, Vec<Vec<TableCellContent>>, Range<usize>),
    TableHead(Vec<TableCellContent>),
    TableRow(Vec<TableCellContent>),
    TableCell(InlineBuilder, Range<usize>),
    FootnoteDef(String, Vec<MdBlock>, Range<usize>),
    Html(String, Range<usize>),
    Image(String, String, Range<usize>),
}

pub(super) fn ensure_inline<'a>(stack: &'a mut Vec<Container>, range: &Range<usize>) -> Option<&'a mut InlineBuilder> {
    if matches!(stack.last(), Some(Container::ListItem(..))) {
        stack.push(Container::Paragraph(InlineBuilder::new(range.start), range.clone(), true));
    } else if let Some(Container::Paragraph(_, r, true)) = stack.last_mut() {
        r.end = r.end.max(range.end);
    } else if !matches!(
        stack.last(),
        Some(Container::Paragraph(..) | Container::Heading(..) | Container::TableCell(..))
    ) {
        // 段落被行间公式切分后的后续文字：顶层/容器里重新开隐式段落。
        stack.push(Container::Paragraph(InlineBuilder::new(range.start), range.clone(), true));
    }
    active_inline(stack)
}

pub(super) fn active_inline(stack: &mut [Container]) -> Option<&mut InlineBuilder> {
    for c in stack.iter_mut().rev() {
        match c {
            Container::Paragraph(b, _, _)
            | Container::Heading(_, _, b, _)
            | Container::TableCell(b, _) => return Some(b),
            _ => {}
        }
    }
    None
}
