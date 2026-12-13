//! blocks 组：画布上的交互块——复选框、标题折叠、表格（点击定位、Tab、工具栏）、
//! `/` 与 `[[` 补全、输入法组字、右键菜单与格式工具栏。

use crate::support::app::{E2eApp, Setup};
use crate::support::ui::id_name;
use gpui_kit::test::TestQueryExt as _;
use mp_editor::AppCommand;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "blocks/checkbox_and_fold", group: "blocks", setup: boot_default(), run: checkbox_and_fold },
        crate::Scenario { id: "blocks/table_editing", group: "blocks", setup: boot_default(), run: table_editing },
        crate::Scenario { id: "blocks/slash_quick_insert", group: "blocks", setup: boot_default(), run: slash_quick_insert },
        crate::Scenario { id: "blocks/wiki_link_completion", group: "blocks", setup: boot_default(), run: wiki_link_completion },
        crate::Scenario { id: "blocks/ime_composition", group: "blocks", setup: boot_default(), run: ime_composition },
        crate::Scenario { id: "blocks/context_menu_and_toolbar", group: "blocks", setup: boot_default(), run: context_menu_and_toolbar },
    ]
}

/// 上一帧排版的顶层块数。
fn block_count(app: &mut E2eApp) -> usize {
    app.pump();
    app.read(|win, _| win.laid_doc.blocks.len())
}

/// 上一帧登记的、id 以 `prefix` 开头的元素 id。
fn rendered_ids(app: &mut E2eApp, prefix: &str) -> Vec<String> {
    app.pump();
    app.with_raw(|window, _| {
        window
            .elements()
            .iter()
            .filter_map(|el| el.path().last().map(id_name))
            .filter(|id| id.starts_with(prefix))
            .collect()
    })
}

fn expect_blocks(app: &mut E2eApp, expected: usize, what: &str) {
    let got = block_count(app);
    if got != expected {
        app.trace.fail(what.to_string(), format!("排版出 {got} 个块"));
    }
}

fn expect_popup(app: &mut E2eApp, expected: &str) {
    let expected = expected.to_string();
    app.step(format!("expect popup {expected}"), move |app| {
        let got = app.ui().popup.unwrap_or_else(|| "None".into());
        // 右键菜单的弹层名带坐标，只比对种类。
        let ok = got == expected || (expected == "ContextMenu" && got.starts_with("ContextMenu"));
        if !ok {
            app.trace.fail(format!("popup = {expected}"), format!("popup = {got}"));
        }
    });
}

/// 光标所在的表格单元格：`(源码行号, 列下标)`，都从光标前有多少个竖线推出来。
fn caret_cell(app: &mut E2eApp) -> (usize, usize) {
    app.read(|win, _| {
        let tab = win.manager.active_tab().expect("active tab");
        let pos = tab.selection.primary_position().unwrap_or(0);
        let line = tab.document.char_to_line(pos);
        let line_start = tab.document.line_to_char(line);
        let col = tab.document.line_text(line).chars().take(pos - line_start).filter(|&c| c == '|').count();
        (line + 1, col.saturating_sub(1))
    })
}

fn expect_cell(app: &mut E2eApp, row: usize, col: usize) {
    app.step(format!("expect caret in cell (row {row}, col {col})"), move |app| {
        let got = caret_cell(app);
        if got != (row, col) {
            app.trace.fail(format!("光标在表格第 {row} 行第 {col} 列"), format!("光标在第 {} 行第 {} 列", got.0, got.1));
        }
    });
}

/// 复选框点击即切换；点标题左侧的箭头折叠 / 展开它管辖的一节。
fn checkbox_and_fold(app: &mut E2eApp) {
    let text = "# 标题\n\n## 可折叠\n\n- [ ] 买牛奶\n- [x] 写作业\n\n## 另一节\n\n正文\n";
    app.seed_str("fold.md", text);
    app.open("fold.md");
    app.step("two checkbox hit areas", |app| {
        let n = app.hit_rects("Checkbox").len();
        if n != 2 {
            app.trace.fail("2 个复选框热区", format!("{n} 个"));
        }
    });
    app.click_hit("Checkbox", 0);
    app.expect_text("# 标题\n\n## 可折叠\n\n- [x] 买牛奶\n- [x] 写作业\n\n## 另一节\n\n正文\n");
    app.click_hit("Checkbox", 0);
    app.expect_text(text);
    app.click_hit("Checkbox", 1);
    app.expect_text_contains("- [ ] 写作业");
    app.expect_dirty(true);

    // 折叠「## 可折叠」：它下面的列表从排版里消失；再点一次恢复。
    expect_blocks(app, 5, "折叠前有 5 个块");
    app.click_hit("HeadingFold", 1);
    expect_blocks(app, 4, "折叠后列表不再排版");
    app.expect_text_contains("- [ ] 写作业");
    app.click_hit("HeadingFold", 1);
    expect_blocks(app, 5, "展开后恢复 5 个块");
}

/// 表格：点单元格把光标放进去并弹出表格工具栏；Tab / Shift+Tab 在单元格间走，
/// 不落进分隔行；工具栏始终对着光标所在的那一格，光标离开表格就消失。
///
/// 回归：工具栏的目标格是点单元格那一刻记下的——用 Tab 把光标挪走之后仍作用在
/// 原来那一格；「+列」之后再点「−列」切到半张表写回，还吃掉表格后面的空行。
fn table_editing(app: &mut E2eApp) {
    app.seed_str("table.md", "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");
    app.open("table.md");
    app.step("six cell hit areas", |app| {
        let n = app.hit_rects("TableCell").len();
        if n != 6 {
            app.trace.fail("6 个单元格热区", format!("{n} 个"));
        }
    });
    // 文档以表格开头，打开时光标在表头首格：工具栏已经挂在那一格上。
    app.expect_visible("tbl-toolbar");

    // 点数据行 1 第 1 列：光标落进这一格，工具栏跟着过来。
    app.click_hit("TableCell", 2);
    app.expect_visible("tbl-toolbar");
    expect_cell(app, 3, 0);
    // Tab / Shift+Tab 在单元格间走，不落进 `| --- |` 分隔行；工具栏一直在。
    app.press("tab");
    expect_cell(app, 3, 1);
    app.press("tab");
    expect_cell(app, 4, 0);
    app.press("shift-tab");
    expect_cell(app, 3, 1);
    app.press("shift-tab");
    expect_cell(app, 3, 0);
    // 行首格 Shift+Tab：越过分隔行，回到表头最后一格。
    app.press("shift-tab");
    expect_cell(app, 1, 1);
    app.press("shift-tab");
    expect_cell(app, 1, 0);
    // 表头首格 Shift+Tab：到头了停在原格。
    app.press("shift-tab");
    expect_cell(app, 1, 0);
    app.expect_visible("tbl-toolbar");
    // 在单元格里输入。
    app.type_text("头");
    app.expect_text("| 头甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");

    // 工具栏对着光标所在的表头首格。「+列」：新列插在它右边，光标落进新列；
    // 表格后面的空行还在。
    app.click("tb-ac-hit");
    app.expect_text("| 头甲 |  | 乙 |\n| --- | --- | --- |\n| 一 |  | 二 |\n| 三 |  | 四 |\n\n后续段落\n");
    expect_cell(app, 1, 1);
    app.expect_visible("tbl-toolbar");
    // 紧接着「−列」正好撤掉刚加的这一列；光标退到同一下标的列（现在是最后一列）。
    app.click("tb-dc-hit");
    app.expect_text("| 头甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");
    expect_cell(app, 1, 1);
    // 点工具栏不夺走正文焦点：接着敲字落在光标处。
    app.type_text("丙");
    app.expect_text("| 头甲 | 丙乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");

    // 回到表头首格「+行」：插到第一个数据行之前，光标落进新行同一列。
    app.press("shift-tab");
    expect_cell(app, 1, 0);
    app.click("tb-ar-hit");
    app.expect_text("| 头甲 | 丙乙 |\n| --- | --- |\n|  |  |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");
    expect_cell(app, 3, 0);
    app.type_text("新");
    // 空白格里打字不贴着竖线：让过一格占位空白。
    app.expect_text("| 头甲 | 丙乙 |\n| --- | --- |\n| 新 |  |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");
    // 「−行」删掉光标所在的新行；下一行挪到这个行号上，再按一次删的就是它。
    app.click("tb-dr-hit");
    app.expect_text("| 头甲 | 丙乙 |\n| --- | --- |\n| 一 | 二 |\n| 三 | 四 |\n\n后续段落\n");
    expect_cell(app, 3, 0);
    app.click("tb-dr-hit");
    app.expect_text("| 头甲 | 丙乙 |\n| --- | --- |\n| 三 | 四 |\n\n后续段落\n");
    expect_cell(app, 3, 0);

    // 光标离开表格：工具栏收起；回到表格里再出现。方向键从表头直接走到下一个数据行
    // （分隔行不占视觉行），工具栏跟着光标。
    app.press("cmd-down");
    app.expect_hidden("tbl-toolbar");
    app.press("cmd-up");
    app.expect_visible("tbl-toolbar");
    expect_cell(app, 1, 0);
    app.press("down");
    app.expect_visible("tbl-toolbar");
    expect_cell(app, 3, 0);

    // 末行末格 Tab：追加一行，光标落在新行第一格，接着就能打字。
    app.click_hit("TableCell", 3);
    app.expect_visible("tbl-toolbar");
    expect_cell(app, 3, 1);
    app.press("tab");
    expect_cell(app, 4, 0);
    app.type_text("尾");
    app.expect_text("| 头甲 | 丙乙 |\n| --- | --- |\n| 三 | 四 |\n| 尾  |   |\n\n后续段落\n");
}
/// `/` 唤起快速插入：边打边筛，回车插入选中项；Esc 收起；也能用鼠标点选。
/// 段落中间插块不粘连后面的文字；没有匹配项时回车照常换行。
fn slash_quick_insert(app: &mut E2eApp) {
    app.command(AppCommand::FileNew);
    app.focus_editor();
    app.press("cmd-up");
    app.type_text("/");
    expect_popup(app, "QuickInsert()");
    app.expect_visible("qi-pop");
    app.type_text("tab");
    expect_popup(app, "QuickInsert(tab)");
    app.step("menu is filtered to the table items", |app| {
        let items: Vec<String> = rendered_ids(app, "qi-").into_iter().filter(|id| id[3..].chars().all(|c| c.is_ascii_digit())).collect();
        if items.len() != 2 {
            app.trace.fail("筛出 2 项（表格、目录）", format!("{} 项: {items:?}", items.len()));
        }
    });
    // ↓ 选第二项（目录）。
    app.press("down");
    app.press("enter");
    app.expect_text("[TOC]\n");
    expect_popup_str_none(app);

    // 段落中间打 `/hr`：分隔线另起一行插成独立的块，光标落到它后面的空行；
    // 补全是一步撤销。
    app.command(AppCommand::FileNew);
    app.focus_editor();
    app.press("cmd-up");
    app.type_text("笔记/hr");
    expect_popup(app, "QuickInsert(hr)");
    app.press("enter");
    expect_popup_str_none(app);
    // 分隔线模板自带一个前导换行：`笔记\n---` 会被读成二级标题，所以前面留空行。
    app.expect_text("笔记\n\n---\n\n");
    app.expect_caret(5, 1);
    app.accel("edit.undo");
    app.expect_text("笔记/hr");

    // Esc 收起菜单：已经打出来的字符留在文档里，不插入任何模板。
    app.type_text("/h");
    expect_popup(app, "QuickInsert(h)");
    app.press("escape");
    expect_popup_str_none(app);
    app.expect_text("笔记/hr/h");

    // 没有匹配项：弹层提示一行；回车不插入任何东西，照常换行。
    app.type_text("/zzz");
    expect_popup(app, "QuickInsert(zzz)");
    app.expect_visible("qi-none");
    app.press("enter");
    expect_popup_str_none(app);
    app.expect_text("笔记/hr/h/zzz\n");
    app.expect_caret(2, 1);

    // 光标后面还有文字时 `/code`：代码块整块独占，后面的文字另起一行，不粘到
    // 收尾围栏上。
    app.seed_str("mid.md", "前 后\n");
    app.open("mid.md");
    app.click_byte(0, 0.9);
    app.expect_caret(1, 2);
    app.type_text("/code");
    expect_popup(app, "QuickInsert(code)");
    app.press("enter");
    app.expect_text("前\n```rust\n\n```\n 后\n");
    app.expect_caret(3, 1);

    // 鼠标点选：`/quo` 筛出「引用」，点第一项。点菜单不挪光标。
    app.command(AppCommand::FileNew);
    app.focus_editor();
    app.press("cmd-up");
    app.type_text("/quo");
    expect_popup(app, "QuickInsert(quo)");
    app.click("qi-0");
    expect_popup_str_none(app);
    app.expect_text("> ");
    app.type_text("引用");
    app.expect_text("> 引用");

    // 光标挪走后弹层作废：不再吞方向键，回车照常换行。回归：弹层不校验自己还
    // 对不对得上触发文字，挪走后按回车会把触发位置到光标之间的内容换成模板。
    app.seed_str("stale.md", "第一行\n第二行\n");
    app.open("stale.md");
    app.click_byte(6, 0.9);
    app.expect_caret(1, 4);
    app.type_text("/tab");
    expect_popup(app, "QuickInsert(tab)");
    app.press("home");
    app.expect_hidden("qi-pop");
    app.press("down");
    expect_popup_str_none(app);
    app.expect_caret(2, 1);
    app.press("enter");
    app.expect_text("第一行/tab\n\n第二行\n");
}

fn expect_popup_str_none(app: &mut E2eApp) {
    app.expect_ui("no popup", "popup = None", |ui| ui.popup.is_none());
}

/// `[[` 唤起双链补全：按文件名筛选，回车补全成 `[[文件名]]`。
fn wiki_link_completion(app: &mut E2eApp) {
    app.seed_str("target.md", "# Target\n");
    app.seed_str("hub.md", "链接：\n");
    let root = app.root.clone();
    app.step("add workspace root", |app| {
        app.update_entity(|win, window, cx| markpure::commands_exec::add_workspace_root(win, &root, window, cx));
    });
    app.open("hub.md");
    app.focus_editor();
    app.press("cmd-down");
    app.type_text("[[");
    expect_popup(app, "WikiLink()");
    app.step("workspace files are offered", |app| {
        let items: Vec<String> = rendered_ids(app, "wl-").into_iter().filter(|id| id[3..].chars().all(|c| c.is_ascii_digit())).collect();
        if items.len() != 2 {
            app.trace.fail("列出工作区里的 2 个文件", format!("{} 项: {items:?}", items.len()));
        }
    });
    app.type_text("tar");
    expect_popup(app, "WikiLink(tar)");
    app.press("enter");
    expect_popup_str_none(app);
    app.expect_text("链接：\n[[target]]");
    app.expect_caret(2, 11);
    // 补全之后接着打字落在链接后面。
    app.type_text("。");
    app.expect_text("链接：\n[[target]]。");
    // 没有匹配的文件：提示一行；Esc 收起，已经打出来的字符（连同自动配对的
    // 闭合括号）原样留下。
    app.type_text("[[zzz");
    expect_popup(app, "WikiLink(zzz)");
    app.expect_visible("wl-none");
    app.press("escape");
    expect_popup_str_none(app);
    app.expect_text("链接：\n[[target]]。[[zzz]]");
}

/// 输入法组字：预编辑文本不进文档；上屏时才落进去，且不吞掉光标后面的字；
/// 放弃组字不留下任何痕迹。
fn ime_composition(app: &mut E2eApp) {
    app.seed_str("ime.md", "AB\n");
    app.open("ime.md");
    // 光标放在 A 和 B 之间。
    app.click_byte(1, 0.1);
    app.expect_caret(1, 2);

    app.ime_compose("z");
    app.expect_text("AB\n");
    app.ime_compose("zhong");
    app.expect_text("AB\n");
    app.step("preedit is pending", |app| {
        let preedit = app.read(|win, _| win.manager.active_tab().and_then(|t| t.ime_preedit.clone()));
        if preedit.as_deref() != Some("zhong") {
            app.trace.fail("预编辑文本为 zhong", format!("{preedit:?}"));
        }
    });
    // 系统带着被标记区间提交。
    app.ime_commit_marked("中");
    app.expect_text("A中B\n");
    app.expect_caret(1, 3);
    app.step("preedit cleared after commit", |app| {
        let preedit = app.read(|win, _| win.manager.active_tab().and_then(|t| t.ime_preedit.clone()));
        if preedit.is_some() {
            app.trace.fail("上屏后没有预编辑文本", format!("{preedit:?}"));
        }
    });

    // 选区上组字再上屏：选中的文字被替换。
    app.press("shift-right");
    app.expect_selection("B");
    app.ime_compose("wen");
    app.ime_commit_marked("文");
    app.expect_text("A中文\n");

    // 放弃组字。
    app.ime_compose("x");
    app.ime_cancel();
    app.expect_text("A中文\n");
    app.press("backspace");
    app.expect_text("A中\n");
}

/// 编辑器右键菜单（复制 / 粘贴）、选区上方的浮动格式条、顶部格式工具栏。
/// 回归：这些浮层此前不挡鼠标按下，事件落到画布上先把选区清掉了——右键菜单的
/// 「复制」复制不到东西，浮动格式条的「加粗」只会取消选中。
fn context_menu_and_toolbar(app: &mut E2eApp) {
    app.seed_str("edit.md", "alpha beta gamma\n");
    app.open("edit.md");
    // 选中 beta 并在它上面右键。
    let (x0, y) = anchor_xy(app, 6);
    let (x1, _) = anchor_xy(app, 10);
    app.drag_canvas((x0, y), (x1, y));
    app.expect_selection("beta");
    app.right_click_canvas(x0 + 4.0, y);
    expect_popup(app, "ContextMenu");
    app.expect_visible("ctx-pop");
    app.expect_selection("beta");
    app.click("ctx-cp");
    expect_popup_str_none(app);
    app.expect_selection("beta");
    app.step("copy puts the selection on the clipboard", |app| {
        let got = app.clipboard_text();
        if got.as_deref() != Some("beta") {
            app.trace.fail("剪贴板 = \"beta\"", format!("剪贴板 = {got:?}"));
        }
    });

    // 选区上方的浮动格式条：点「代码」把选区包进行内代码，选区保留。
    app.expect_visible("sel-toolbar");
    app.click("sb-c-hit");
    app.expect_text("alpha `beta` gamma\n");
    app.expect_selection("beta");

    // 行尾右键粘贴：粘贴的内容不自动配对。
    app.press("cmd-up end");
    app.right_click_canvas(x1 + 60.0, y);
    app.click("ctx-ps");
    app.expect_text("alpha `beta` gammabeta\n");

    // 顶部格式工具栏：标题 2、无序列表、撤销 / 重做。
    app.focus_editor();
    app.click("ft-h2-hit");
    app.expect_text("## alpha `beta` gammabeta\n");
    app.click("ft-ul-hit");
    app.expect_text("- ## alpha `beta` gammabeta\n");
    app.click("ft-undo-hit");
    app.expect_text("## alpha `beta` gammabeta\n");
    app.click("ft-redo-hit");
    app.expect_text("- ## alpha `beta` gammabeta\n");
    // 点完工具栏不夺走正文焦点：直接敲字落在光标处。
    app.type_text("!");
    app.expect_text("- ## alpha `beta` gammabeta!\n");
}

/// 某个源码字节对应的排版位置（相对画布左上角）。
fn anchor_xy(app: &mut E2eApp, byte: usize) -> (f32, f32) {
    app.pump();
    app.read(|win, _| {
        let scroll = win.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0);
        let (x, y, h) = win.laid_doc.byte_to_point(byte).expect("byte has a laid-out position");
        (x, y + h * 0.5 - scroll)
    })
}
