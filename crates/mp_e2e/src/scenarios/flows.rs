//! flows 组：日常写作的主干流程——插入链接 / 图片、代码块里打字与换行、引用与标题的
//! 回车、缓存命中块的位置、撤销历史面板。

use crate::support::app::{E2eApp, Setup};

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "flows/link_and_image_prompt", group: "flows", setup: boot_default(), run: link_and_image_prompt },
        crate::Scenario { id: "flows/code_block_typing", group: "flows", setup: boot_default(), run: code_block_typing },
        crate::Scenario { id: "flows/quote_heading_enter", group: "flows", setup: boot_default(), run: quote_heading_enter },
        crate::Scenario { id: "flows/cache_positions_follow_edits", group: "flows", setup: boot_default(), run: cache_positions_follow_edits },
        crate::Scenario { id: "flows/undo_tree_panel", group: "flows", setup: boot_default(), run: undo_tree_panel },
    ]
}

/// 启动时的欢迎页是一个标题为「未命名」的干净标签页。流程场景从空标签栏开始：
/// 先把它关掉，之后打开的第一个文件就是第一个标签页。
fn close_welcome(app: &mut E2eApp) {
    app.command(mp_editor::AppCommand::FileCloseTab);
    app.expect_tabs(&[]);
}

/// 插入链接 / 图片：选中文字后点浮动条的「链接」→ 弹窗的输入框已经聚焦 → 回车即确定。
/// 回归：弹窗永远插入写死的 `[link](url)`，选中的文字被整段替换掉；弹窗里按回车没有
/// 反应，只能去点按钮；工具栏的「插入图片」打开的是链接弹窗，插进去的是链接。
fn link_and_image_prompt(app: &mut E2eApp) {
    close_welcome(app);
    app.seed_str("l.md", "看 文档\n");
    app.open("l.md");
    // 字节：`看` 0–3、空格 3、`文档` 4–10。
    app.drag_bytes(4, 0.1, 7, 0.9);
    app.expect_selection("文档");
    app.click("sb-l-hit");
    app.expect_modal("LinkPrompt");
    app.type_into_focused("https://markpure.app");
    app.press("enter");
    app.expect_no_modal();
    let linked = "看 [文档](https://markpure.app)\n";
    app.expect_text(linked);

    // 确定后焦点回到编辑区，光标落在链接后面：接着打字接在后面，回车也没有多插换行。
    app.type_text("!");
    let after = "看 [文档](https://markpure.app)!\n";
    app.expect_text(after);

    // 没有选区时插入图片：工具栏按钮 → 图片弹窗 → 回车 → `![](地址)`，光标在方括号里。
    app.click("ft-img-hit");
    app.expect_modal("ImagePrompt");
    app.type_into_focused("images/a.png");
    app.press("enter");
    app.expect_no_modal();
    app.expect_text("看 [文档](https://markpure.app)!![](images/a.png)\n");
    app.type_text("图");
    let pictured = "看 [文档](https://markpure.app)!![图](images/a.png)\n";
    app.expect_text(pictured);

    // 「取消」：什么都不插。
    app.click("ft-img-hit");
    app.expect_modal("ImagePrompt");
    app.click("ip-cancel-hit");
    app.expect_no_modal();
    app.expect_text(pictured);

    // 图片地址留空：不插入。
    app.click("ft-img-hit");
    app.expect_modal("ImagePrompt");
    app.press("enter");
    app.expect_no_modal();
    app.expect_text(pictured);
}

/// 代码块里打字：回车在代码块里另起一行并沿用缩进（`{` 后缩进一级），不续写列表 /
/// 引用标记；Tab 在光标处缩进；块后的段落照常接着写。
fn code_block_typing(app: &mut E2eApp) {
    close_welcome(app);
    // 代码块里以 `- ` 开头的行只是代码，不是列表项。
    let src = "```txt\n- item\nfn main() {\n}\n```\n\n后文\n";
    app.seed_str("cb.md", src);
    app.open("cb.md");
    // 字节：```txt 0–7；`- item` 7–13；`fn main() {` 14–25；`}` 26；``` 28–31；`后文` 33–39。

    // 行尾回车：不续写 `- `。
    app.click_byte(7, 0.1);
    app.press("end");
    app.expect_caret(2, 7);
    app.press("enter");
    app.expect_text("```txt\n- item\n\nfn main() {\n}\n```\n\n后文\n");
    app.expect_caret(3, 1);
    app.accel("edit.undo");
    app.expect_text(src);

    // `{` 后回车：另起一行并缩进一级。
    app.click_byte(14, 0.1);
    app.press("end");
    app.expect_caret(3, 12);
    app.press("enter");
    app.expect_text("```txt\n- item\nfn main() {\n    \n}\n```\n\n后文\n");
    app.expect_caret(4, 5);
    app.type_text("let x = 1;");
    app.press("enter");
    app.expect_text("```txt\n- item\nfn main() {\n    let x = 1;\n    \n}\n```\n\n后文\n");
    // Tab 在光标处缩进一个单位（默认 4 个空格）。
    app.press("tab");
    app.expect_text("```txt\n- item\nfn main() {\n    let x = 1;\n        \n}\n```\n\n后文\n");

    // 块后的段落照常接着写（点进代码块后面的段落，行尾打字）。
    app.click_byte(57, 0.1);
    app.press("end");
    app.expect_caret(9, 3);
    app.type_text("。");
    app.expect_text("```txt\n- item\nfn main() {\n    let x = 1;\n        \n}\n```\n\n后文。\n");
}

/// 引用与标题的回车：引用行尾回车续写 `> `，空的引用行再回车退出引用；标题行尾回车
/// 另起一段（不续写 `# `），标题中间回车把后半截拆成新的一段。
fn quote_heading_enter(app: &mut E2eApp) {
    close_welcome(app);
    app.seed_str("qh.md", "> 引用\n\n# 标题\n");
    app.open("qh.md");
    // 字节：`> 引用` 0–8；`# 标题` 10–19（`标` 12–15、`题` 15–18）。
    app.click_byte(0, 0.1);
    app.press("end");
    app.press("enter");
    app.expect_text("> 引用\n> \n\n# 标题\n");
    app.expect_caret(2, 3);
    app.type_text("续");
    app.expect_text("> 引用\n> 续\n\n# 标题\n");

    // 空的引用行再回车：退出引用，光标留在原来那一行（现在是空行）。
    app.accel("edit.undo");
    app.expect_text("> 引用\n> \n\n# 标题\n");
    app.expect_caret(2, 3);
    app.press("enter");
    app.expect_text("> 引用\n\n\n# 标题\n");
    app.expect_caret(2, 1);

    // 标题行尾回车：另起一段，不续写 `# `。此时 `# 标题` 从字节 11 开始。
    app.click_byte(11, 0.1);
    app.press("end");
    app.expect_caret(4, 5);
    app.press("enter");
    app.expect_text("> 引用\n\n\n# 标题\n\n");
    app.expect_caret(5, 1);
    app.type_text("正文");
    app.expect_text("> 引用\n\n\n# 标题\n正文\n");

    // 标题中间回车：后半截成为新的一段。click 落在行首列 1，一个 → 越过 `#`、空格，
    // 光标在「标」与「题」之间（列 4）。
    app.click_byte(11, 0.1);
    app.press("right");
    app.expect_caret(4, 4);
    app.press("enter");
    // 中间回车是普通拆行：`题` 直接另起一段，不隔空行（空行只在标题**行尾**回车时
    // 由智能回车补）。
    app.expect_text("> 引用\n\n\n# 标\n题\n正文\n");
    app.expect_caret(5, 1);
}

/// 缓存命中块的位置：在上面增删内容之后，下面没改动的段落照样给出正确的行号、
/// 点击落点与热区。回归：排版缓存按内容做键，命中旧条目时带着上一次排版的
/// 源字节与起始行号——行号栏少一行，点进去光标落在旧字节上。
fn cache_positions_follow_edits(app: &mut E2eApp) {
    app.seed_str("cp.md", "aaa\n\nbbb\n\nccc\n\n- [ ] 任务\n");
    app.open("cp.md");
    // 初始行号：四个块各占一行（1、3、5、7）。
    app.step("gutter lines at first", |app| {
        app.pump();
        let got = app.read(|win, _| win.last_gutter.iter().map(|g| g.line).collect::<Vec<_>>());
        if got != [1, 3, 5, 7] {
            app.trace.fail("行号 [1, 3, 5, 7]", format!("{got:?}"));
        }
    });
    // 第一段行尾回车再打字：回车打在段落内部，`aaa` 与 `fff` 成为同一段落的两个
    // 软换行行（行号 1、2），后面的块整体下移一行（4、6、8）。
    app.click_byte(0, 0.1);
    app.press("end");
    app.press("enter");
    app.type_text("fff");
    app.step("gutter shifts down after the insert", |app| {
        app.pump();
        let got = app.read(|win, _| win.last_gutter.iter().map(|g| g.line).collect::<Vec<_>>());
        if got != [1, 2, 4, 6, 8] {
            app.trace.fail("行号 [1, 2, 4, 6, 8]", format!("{got:?}"));
        }
    });
    // 点第三段 bbb 的开头：光标落在那个字上（不是旧行号对应的字节）。
    // 新文本：`aaa\nfff` 0–8、bbb 10–13、ccc 15–18、任务列表 21–…。bbb 在第 4 行。
    app.click_byte(10, 0.1);
    app.expect_caret(4, 2);
    // 复选框热区仍指向新位置的标记：点击切换的是这一行。
    app.click_hit("Checkbox", 0);
    app.expect_text_contains("- [x] 任务");
    // 撤销掉输入与回车（快照按笔合并，多撤几步）：行号回到 4 个。
    for _ in 0..6 {
        app.accel("edit.undo");
    }
    app.step("gutter restores after undo", |app| {
        app.pump();
        let got = app.read(|win, _| win.last_gutter.iter().map(|g| g.line).collect::<Vec<_>>());
        if got != [1, 3, 5, 7] {
            app.trace.fail("行号回到 [1, 3, 5, 7]", format!("{got:?}"));
        }
    });
}

/// 撤销历史面板：节点列表跟着编辑走，点历史节点回到那一步；重做回到最新；
/// 工具栏的撤销同样回退一步。
fn undo_tree_panel(app: &mut E2eApp) {
    app.seed_str("u.md", "# 甲\n\n正文\n");
    close_welcome(app);
    app.open("u.md");
    app.expect_tabs(&["u.md"]);
    // 撤销历史是检查器右侧栏的第 4 个标签（大纲、标签、反链、撤销、搜索）。
    app.click("insp-tab-3-hit");
    app.expect_visible("insp-tab-strip");
    app.expect_visible("undo-node-b0");

    app.type_text("尾");
    app.step("a node per edit", |app| {
        let n = app.read(|win, _| win.manager.active_tab().map(|t| t.undo_tree.count()).unwrap_or(0));
        if n < 2 {
            app.trace.fail("至少 2 个节点（根 + 这一次输入）", format!("{n} 个"));
        }
    });
    // 点根节点：回到打开时的文档。
    app.click("undo-node-b0");
    app.expect_text("# 甲\n\n正文\n");
    app.expect_dirty(true);
    // 重做：回到最新状态（光标回到动手前的行首，「尾」接在标题前面）。
    app.accel("edit.redo");
    app.expect_text("尾# 甲\n\n正文\n");
    // 工具栏撤销：从最新节点回退一步。
    app.click("ft-undo-hit");
    app.expect_text("# 甲\n\n正文\n");
    // 工具栏撤销把当前节点退回了父节点；点最新的子节点重做回「尾」。
    app.step("click the latest leaf", |app| {
        let (cur, leaf) = app.read(|win, _| {
            let t = win.manager.active_tab().unwrap();
            (
                t.undo_tree.current_id.clone(),
                t.undo_tree.nodes.get(&t.undo_tree.current_id).and_then(|n| n.child_ids.last().cloned()).unwrap_or_default(),
            )
        });
        assert_ne!(leaf, "", "undo 后当前节点还有子节点（刚才那次输入）");
        assert_ne!(leaf, cur, "点的是另一个节点");
        app.click(format!("undo-node-{leaf}"));
        app.expect_text("尾# 甲\n\n正文\n");
    });
}
