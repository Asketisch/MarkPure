//! 表格的源码几何与工具栏操作：光标所在单元格、Tab 格间跳转的目标、增删行列后
//! 光标的去向。

use crate::live_ops::{insert_inline_text, smart_tab};
use crate::session::TabSession;
use crate::table_cells::{TableCell, TableTool, apply_table_tool, table_cell_at};

use mt_core::selection::Selection;

const TABLE: &str = "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n";

fn session(id: &str, text: &str) -> TabSession {
    let mut tab = TabSession::new_untitled(id, false, 100);
    insert_inline_text(&mut tab, text, 200);
    assert_eq!(tab.document.text_normalized(), text, "夹具原样进文档");
    tab
}

/// 把光标放到 `needle` 第一次出现处，返回它的字符偏移。
fn caret_at(tab: &mut TabSession, needle: &str) -> usize {
    let text = tab.document.text_normalized();
    let pos = tab.document.byte_to_char(text.find(needle).expect("needle exists"));
    tab.selection = Selection::single(pos);
    pos
}

fn caret(tab: &TabSession) -> usize {
    tab.selection.primary_position().unwrap_or(0)
}

/// 光标所在的一行，光标位置画成 `‸`（不含行尾换行）。
fn caret_line(tab: &TabSession) -> String {
    let pos = caret(tab);
    let line = tab.document.char_to_line(pos);
    let text = tab.document.line_text(line);
    let into = pos - tab.document.line_to_char(line);
    let mut halves = text.chars();
    let before: String = halves.by_ref().take(into).collect();
    let after: String = halves.take_while(|&c| c != '\n' && c != '\r').collect();
    format!("{before}‸{after}")
}

/// 工具栏作用在光标所在的那一格上（与界面一致：每次点击都从光标当前位置找）。
fn tool_at_caret(tab: &mut TabSession, tool: TableTool) -> bool {
    let cell = table_cell_at(tab, caret(tab));
    cell.is_some_and(|cell| apply_table_tool(tab, cell, tool, 300))
}

/// 光标所在的单元格：行号把表头算作 0、分隔行不占号；转义的 `\|` 不切分单元格；
/// 停在行尾闭合竖线上算最后一格；分隔行、表格之外返回 `None`。
#[test]
fn table_cell_at_tracks_the_caret() {
    let text = format!("{TABLE}段落\n\n| a \\| b | c |\n| --- | --- |\n| x | y |\n");
    let mut tab = session("t-at", &text);
    let c = |row: usize, col: usize| Some(TableCell { block: 0, row, col });
    let at = |tab: &mut TabSession, needle: &str| {
        caret_at(tab, needle);
        table_cell_at(tab, caret(tab))
    };

    assert_eq!(at(&mut tab, "甲"), c(0, 0), "表头第 1 格");
    assert_eq!(at(&mut tab, "乙"), c(0, 1));
    assert_eq!(at(&mut tab, "一"), c(1, 0), "第一个数据行是第 1 行");
    assert_eq!(at(&mut tab, "二"), c(1, 1));
    assert_eq!(at(&mut tab, "四"), c(2, 1));
    assert_eq!(at(&mut tab, "| 三"), c(2, 0), "停在行首竖线上算这一行的第一格");
    // 行尾闭合竖线：数据行 1 的收尾竖线在「二」后面两个字符处。
    caret_at(&mut tab, "二");
    tab.selection = Selection::single(caret(&tab) + 2);
    assert_eq!(table_cell_at(&tab, caret(&tab)), c(1, 1), "停在闭合竖线上算最后一格");

    assert_eq!(at(&mut tab, "| ---"), None, "分隔行不是单元格");
    assert_eq!(at(&mut tab, "后续段落"), None, "表格之外");
    assert_eq!(table_cell_at(&tab, tab.document.len_chars() + 7), None, "越界的位置");

    // 第二张表：块序号是 2；`a \| b` 是一格。
    let t2 = |row: usize, col: usize| Some(TableCell { block: 2, row, col });
    assert_eq!(at(&mut tab, "| a"), t2(0, 0));
    assert_eq!(at(&mut tab, "b | c"), t2(0, 0), "转义的竖线不切分单元格");
    assert_eq!(at(&mut tab, "c |"), t2(0, 1));
    assert_eq!(at(&mut tab, "x |"), t2(1, 0));
    assert_eq!(at(&mut tab, "y |"), t2(1, 1));

    let empty = TabSession::new_untitled("t-empty", false, 100);
    assert_eq!(table_cell_at(&empty, 0), None);
}

/// 表格工具栏：范围按块序号在当前文档里重新解析。回归：「+列」之后再点「−列」
/// 沿用点单元格那一刻的旧范围，切到半张表写回，得到错位的残表；每次操作还
/// 吃掉表格后面的一个换行（表格与下一段之间的空行消失）。
#[test]
fn table_toolbar_ops_resolve_the_table_fresh_each_time() {
    let mut tab = session("t-tool", TABLE);
    caret_at(&mut tab, "一");
    // 新列插在光标那列的右侧，光标跟着落进新列。
    assert!(tool_at_caret(&mut tab, TableTool::AddColumn));
    assert_eq!(
        tab.document.text_normalized(),
        "| 甲 |  | 乙 |\n| --- | --- | --- |\n| 一 |  | 二 |\n| 三 |  | 四 |\n\n后续段落\n"
    );
    assert_eq!(caret_line(&tab), "| 一 |‸  | 二 |", "空白格：停在第一格空白上");
    // 紧接着「−列」正好撤掉刚加的这一列：文本原样复原，后面的空行还在。
    assert!(tool_at_caret(&mut tab, TableTool::DeleteColumn));
    assert_eq!(tab.document.text_normalized(), TABLE, "加一列再删这一列，文本复原");
    assert_eq!(caret_line(&tab), "| 一 | ‸二 |", "删掉后光标退到同一下标的列");

    // 「−列」删的是光标那一列；它是最后一列时退到上一列。
    caret_at(&mut tab, "一");
    assert!(tool_at_caret(&mut tab, TableTool::DeleteColumn));
    assert_eq!(
        tab.document.text_normalized(),
        "| 乙 |\n| --- |\n| 二 |\n| 四 |\n\n后续段落\n"
    );
    assert_eq!(caret_line(&tab), "| ‸二 |");

    // 在单元格里打过字之后表格变长：按打字之前的文本算出的范围已经过期，
    // 工具栏照样作用在整张表上。
    let mut typed = session("t-typed", TABLE);
    // 工具栏挂上的是打字之前的单元格坐标。
    caret_at(&mut typed, "一");
    let stale = table_cell_at(&typed, caret(&typed)).expect("still in the table");
    insert_inline_text(&mut typed, "很长很长", 300);
    assert!(apply_table_tool(&mut typed, TableCell { col: 1, ..stale }, TableTool::DeleteColumn, 400));
    assert_eq!(
        typed.document.text_normalized(),
        "| 甲 |\n| --- |\n| 很长很长一 |\n| 三 |\n\n后续段落\n",
        "按当前文档重新找表格范围"
    );

    // 越界的操作不改文档：不留空的撤销记录，表格的原始写法也原样保留。
    let odd_text = "|甲|乙|\n|---|---|\n|一|二|\n";
    let mut odd = session("t-odd", odd_text);
    let undo_before = odd.undo_tree.count();
    caret_at(&mut odd, "一");
    let cell = table_cell_at(&odd, caret(&odd)).expect("in the table");
    assert!(!apply_table_tool(&mut odd, TableCell { col: 5, ..cell }, TableTool::DeleteColumn, 300), "删不存在的列");
    assert!(!apply_table_tool(&mut odd, TableCell { block: 7, ..cell }, TableTool::AddRow, 300), "块序号不存在");
    assert_eq!(odd.document.text_normalized(), odd_text);
    assert_eq!(odd.undo_tree.count(), undo_before, "越界的操作不留撤销记录");
    // 越过行尾闭合竖线、或整篇文档末尾：不在单元格里，工具栏没有目标。
    caret_at(&mut odd, "\n");
    assert_eq!(table_cell_at(&odd, caret(&odd)), None, "表头行行尾");
    odd.selection = Selection::single(odd.document.len_chars());
    assert_eq!(table_cell_at(&odd, caret(&odd)), None, "文档末尾");
}

/// 加行 / 加列之后光标落进新行 / 新列；删掉之后停在同一下标的行 / 列，已经是
/// 最后一个就退到上一个。连续点击不会错位。回归：此前目标格是点单元格那一刻
/// 记下的，Tab 把光标挪走之后工具栏仍作用在原来那一格；行号还差一。
#[test]
fn table_toolbar_rows_follow_the_caret() {
    let text = "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n";
    let mut tab = session("t-rows", text);
    caret_at(&mut tab, "一");
    assert!(tool_at_caret(&mut tab, TableTool::AddRow));
    assert_eq!(
        tab.document.text_normalized(),
        "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n|  |  |\n| 三 | 四 |\n",
        "+行插在光标那一行之后"
    );
    assert_eq!(caret_line(&tab), "|‸  |  |", "光标落进新行同一列");
    assert!(tool_at_caret(&mut tab, TableTool::DeleteRow));
    assert_eq!(tab.document.text_normalized(), text, "−行删掉新行，复原");
    assert_eq!(caret_line(&tab), "| ‸三 | 四 |", "下一行挪到了这个行号上，光标就在它上面");

    // 连续删：最后一行删掉之后退到上一行，删光数据行后退到表头。
    assert!(tool_at_caret(&mut tab, TableTool::DeleteRow));
    assert_eq!(tab.document.text_normalized(), "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n");
    assert_eq!(caret_line(&tab), "| ‸一 | 二 |");
    assert!(tool_at_caret(&mut tab, TableTool::DeleteRow));
    assert_eq!(tab.document.text_normalized(), "| 甲 | 乙 |\n| --- | --- |\n", "删到只剩表头");
    assert_eq!(caret_line(&tab), "| ‸甲 | 乙 |");
    assert!(!tool_at_caret(&mut tab, TableTool::DeleteRow), "表头上没有「−行」");

    // 表头上「+行」：插到第一个数据行之前，光标落进新行。
    assert!(tool_at_caret(&mut tab, TableTool::AddRow));
    assert_eq!(tab.document.text_normalized(), "| 甲 | 乙 |\n| --- | --- |\n|  |  |\n");
    assert_eq!(table_cell_at(&tab, caret(&tab)), Some(TableCell { block: 0, row: 1, col: 0 }));

    // 列同理；最后一列不被删光（表格至少留一列）。
    let mut cols = session("t-cols", "| 甲 | 乙 | 丙 |\n| --- | --- | --- |\n");
    caret_at(&mut cols, "丙");
    assert!(tool_at_caret(&mut cols, TableTool::DeleteColumn));
    assert!(tool_at_caret(&mut cols, TableTool::DeleteColumn));
    assert_eq!(cols.document.text_normalized(), "| 甲 |\n| --- |\n");
    assert_eq!(caret_line(&cols), "| ‸甲 |");
    assert!(!tool_at_caret(&mut cols, TableTool::DeleteColumn), "最后一列不被删光");
    assert_eq!(cols.document.text_normalized(), "| 甲 |\n| --- |\n");
}

/// 空白单元格的起始处打字：让过一格占位空白，字不贴着竖线、列宽不变。回归：
/// 往工具栏加出来的空白格（`|  |`）里打一个字得到 `|新  |`。已有内容的格子、
/// 表格之外、打的字本身是空白时都不受影响。
#[test]
fn typing_in_a_blank_cell_keeps_the_column_width() {
    let mut tab = session("t-type", "| 甲 | 乙 |\n| --- | --- |\n|  |  |\n| 一 | 二 |\n");
    // 第一个空白格的起点（竖线之后），由 Tab 落进去。
    caret_at(&mut tab, "乙");
    smart_tab(&mut tab, false, true, 2, 300);
    assert_eq!(caret_line(&tab), "|‸  |  |");
    insert_inline_text(&mut tab, "新", 400);
    assert_eq!(caret_line(&tab), "| 新‸ |  |");
    // 自动配对的括号同样让过空白。
    smart_tab(&mut tab, false, true, 2, 450);
    assert_eq!(caret_line(&tab), "| 新 |‸  |");
    insert_inline_text(&mut tab, "(", 500);
    assert_eq!(caret_line(&tab), "| 新 | (‸) |");

    // 已有内容的格子：正常插入，不让空白。
    caret_at(&mut tab, "一");
    insert_inline_text(&mut tab, "很", 600);
    assert_eq!(caret_line(&tab), "| 很‸一 | 二 |");
    // 打的是空白本身：原样插入（这是用户在手动补对齐）。
    let mut pad = session("t-pad", "|  |\n| --- |\n");
    pad.selection = Selection::single(1);
    insert_inline_text(&mut pad, " ", 700);
    assert_eq!(caret_line(&pad), "| ‸  |");
    // 表格之外：竖线后面的空白不算占位（普通段落里 `|` 只是一个字符）。
    let mut prose = session("t-prose", "甲 |  乙\n");
    caret_at(&mut prose, "  乙");
    insert_inline_text(&mut prose, "丙", 800);
    assert_eq!(caret_line(&prose), "甲 |丙‸  乙");
}

/// 表格里的 Tab / Shift+Tab 不落进 `| --- | --- |` 分隔行：表头末格 Tab 直接到第一个
/// 数据行，数据行首格 Shift+Tab 回到表头末格。回归：此前 Tab 会把光标带进分隔行，
/// 行首格 Shift+Tab 原地不动。
#[test]
fn table_tab_skips_the_delimiter_row() {
    let text = "| a | b |\n| --- | --- |\n| c | d |\n| e | f |";
    let mut tab = session("t-nav", text);
    let (header_b, row1_c, row1_d) = (caret_at(&mut tab, "b |"), caret_at(&mut tab, "c |"), caret_at(&mut tab, "d |"));

    tab.selection = Selection::single(header_b);
    smart_tab(&mut tab, false, true, 2, 300);
    assert_eq!(caret(&tab), row1_c, "表头末格 Tab 跳过分隔行");

    smart_tab(&mut tab, false, true, 2, 300);
    assert_eq!(caret(&tab), row1_d, "同一行里进下一格");
    smart_tab(&mut tab, true, true, 2, 300);
    assert_eq!(caret(&tab), row1_c, "Shift+Tab 回到本行上一格");
    smart_tab(&mut tab, true, true, 2, 300);
    assert_eq!(caret(&tab), header_b, "行首格 Shift+Tab 跳过分隔行回到表头末格");

    caret_at(&mut tab, "e |");
    smart_tab(&mut tab, true, true, 2, 300);
    assert_eq!(caret(&tab), row1_d, "末行首格 Shift+Tab 回到上一行末格");
    // 表头首格 Shift+Tab：上面没有表格行了，停在原格、不改文档。
    tab.selection = Selection::single(2);
    smart_tab(&mut tab, true, true, 2, 300);
    assert_eq!(caret(&tab), 2);
    assert_eq!(tab.document.text_normalized(), text);
}

/// Tab 的落点是单元格的内容起点，不是「竖线后面两个字符」：紧凑写法
/// （`|a|b|`）里那是右边的竖线，退格会拆坏表格；空白格里落在第一格空白上。
/// 回归：紧凑表格里 Tab 把光标放到收尾竖线上。
#[test]
fn tab_lands_on_cell_content_not_on_a_pipe() {
    let mut tab = session("t-compact", "|a|b|\n|---|---|\n|c|d|");
    caret_at(&mut tab, "a");
    smart_tab(&mut tab, false, true, 2, 300);
    assert_eq!(caret_line(&tab), "|a|‸b|", "紧凑表格：落在 b 上");
    smart_tab(&mut tab, false, true, 2, 300);
    assert_eq!(caret_line(&tab), "|‸c|d|", "下一行第一格");
    smart_tab(&mut tab, true, true, 2, 300);
    assert_eq!(caret_line(&tab), "|a|‸b|", "回到上一行最后一格");
    // 格子末尾往回：直接到上一格，不先回到本格开头。
    smart_tab(&mut tab, false, true, 2, 300);
    caret_at(&mut tab, "d|");
    tab.selection = Selection::single(caret(&tab) + 1);
    assert_eq!(caret_line(&tab), "|c|d‸|");
    smart_tab(&mut tab, true, true, 2, 300);
    assert_eq!(caret_line(&tab), "|‸c|d|");

    // 空白格：三格空白落在第二格之前（打一个字左右各留一格）；两格及更窄落在第一格上，
    // 都不贴到右边的竖线。
    let mut blank = session("t-blank", "| h | h | h |\n| --- | --- | --- |\n|   |  | |\n");
    blank.selection = Selection::single(2);
    for _ in 0..3 {
        smart_tab(&mut blank, false, true, 2, 300);
    }
    assert_eq!(caret_line(&blank), "| ‸  |  | |", "三格空白");
    smart_tab(&mut blank, false, true, 2, 300);
    assert_eq!(caret_line(&blank), "|   |‸  | |", "两格空白");
    smart_tab(&mut blank, false, true, 2, 300);
    assert_eq!(caret_line(&blank), "|   |  |‸ |", "一格空白");
    smart_tab(&mut blank, true, true, 2, 300);
    assert_eq!(caret_line(&blank), "|   |‸  | |", "往回一格格走");

    // 转义的竖线不是分隔符：`a \| b` 是一格。
    let mut esc = session("t-esc", "| a \\| b | c |\n| --- | --- |\n");
    caret_at(&mut esc, "a ");
    smart_tab(&mut esc, false, true, 2, 300);
    assert_eq!(caret_line(&esc), "| a \\| b | ‸c |", "跳过整格 `a \\| b`");
    smart_tab(&mut esc, true, true, 2, 300);
    assert_eq!(caret_line(&esc), "| ‸a \\| b | c |", "回到上一格的内容起点");
}

/// 表格末行末格按 Tab：追加一个同样列数的空行，光标落在新行第一格；末行没有
/// 换行符时先补上。回归：此前落到缩进分支，往最后一个单元格里塞进了缩进字符。
#[test]
fn tab_in_last_cell_appends_a_row() {
    let mut tab = session("t-row", "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |");
    // 光标在末行第二格的「二」上。
    caret_at(&mut tab, "二");
    smart_tab(&mut tab, false, true, 2, 300);
    assert_eq!(
        tab.document.text_normalized(),
        "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n|   |   |"
    );
    assert_eq!(caret_line(&tab), "| ‸  |   |", "光标在新行第一格第二格空白之前");
    insert_inline_text(&mut tab, "新", 400);
    // 表格里的输入会吃掉一格后面的占位空白，保持列宽不变。
    assert_eq!(
        tab.document.text_normalized(),
        "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 新  |   |"
    );

    // Shift+Tab 往回走，不追加行：打过字之后照样直接到上一格；首格的上面是上一行
    // 的最后一格。
    smart_tab(&mut tab, true, true, 2, 500);
    assert_eq!(tab.document.text_normalized(), "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 新  |   |");
    assert_eq!(caret_line(&tab), "| 一 | ‸二 |");

    // 光标不在末行时不追加：中间一行的末格 Tab 跳到下一行行首。
    let mut mid = session("t-mid", "| a | b |\n| --- | --- |\n| c | d |\n| e | f |");
    let e = caret_at(&mut mid, "e |");
    caret_at(&mut mid, "d |");
    smart_tab(&mut mid, false, true, 2, 300);
    assert_eq!(
        mid.document.text_normalized(),
        "| a | b |\n| --- | --- |\n| c | d |\n| e | f |",
        "表格中间不追加行"
    );
    assert_eq!(caret(&mid), e, "跳到下一行第一格");
}
