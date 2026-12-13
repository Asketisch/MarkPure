//! mouse 组：鼠标定位光标、拖选、双击选词、Shift 扩展选区、带修饰键的方向键。

use crate::support::app::{E2eApp, Setup};
use gpui_kit::Modifiers;

fn boot_default() -> Setup {
    Setup::Config(|_, _| {})
}

pub fn all() -> Vec<crate::Scenario> {
    vec![
        crate::Scenario { id: "mouse/click_places_caret", group: "mouse", setup: boot_default(), run: click_places_caret },
        crate::Scenario { id: "mouse/drag_selects", group: "mouse", setup: boot_default(), run: drag_selects },
        crate::Scenario { id: "mouse/double_click_selects_word", group: "mouse", setup: boot_default(), run: double_click_selects_word },
        crate::Scenario { id: "mouse/shift_extends_selection", group: "mouse", setup: boot_default(), run: shift_extends_selection },
        crate::Scenario { id: "mouse/modified_arrows", group: "mouse", setup: boot_default(), run: modified_arrows },
    ]
}

/// 某个源码字节对应的排版位置（相对画布左上角）：等同用户把鼠标移到那个字上。
fn anchor_xy(app: &mut E2eApp, byte: usize) -> (f32, f32) {
    app.pump();
    app.read(|win, _| {
        let scroll = win.manager.active_tab().map(|t| t.scroll_y).unwrap_or(0.0);
        let (x, y, h) = win.laid_doc.byte_to_point(byte).expect("byte has a laid-out position");
        (x, y + h * 0.5 - scroll)
    })
}

/// 点在字上光标就落在那里；点完接着敲，文字插在点到的位置。
fn click_places_caret(app: &mut E2eApp) {
    // 字节偏移：第0 一3 行6 ␣9 hello10 ␣15 world16 ⏎21 第22 二25 行28 ␣31 你32 好35 ⏎38
    app.seed_str("click.md", "第一行 hello world\n第二行 你好\n");
    app.open("click.md");

    // 点英文单词的左半边：光标落在这个词的开头（字符 5 → 第 1 行第 5 列）。
    app.click_byte(10, 0.2);
    app.expect_caret(1, 5);
    app.expect_selection("");
    // 点中文字：光标落在那个字之前。
    app.click_byte(35, 0.2);
    app.expect_caret(2, 6);
    app.type_text("X");
    app.expect_text("第一行 hello world\n第二行 你X好\n");

    // 点一行右边的空白：光标落到行尾。
    let (x_end, y) = anchor_xy(app, 39);
    app.click_canvas(x_end + 120.0, y);
    app.expect_caret(2, 8);
    app.type_text("!");
    app.expect_text("第一行 hello world\n第二行 你X好!\n");
    // 点下面没有内容的空白：光标落到最后一个块的末尾；再按 → 走到文档末尾
    // （文本以换行结尾，末尾是一个空行）就停住，不会越界。
    app.click_canvas(300.0, y + 400.0);
    app.expect_caret(2, 9);
    app.press("right");
    app.expect_caret(3, 1);
    app.press("right");
    app.expect_caret(3, 1);
}

/// 按住左键拖过一段文字：选中它；敲字替换选区。
fn drag_selects(app: &mut E2eApp) {
    app.seed_str("drag.md", "alpha beta gamma\n");
    app.open("drag.md");
    let (x0, y) = anchor_xy(app, 6);
    let (x1, _) = anchor_xy(app, 11);
    app.drag_canvas((x0, y), (x1, y));
    app.expect_selection("beta ");
    // 反向拖（从右往左）同样选中。
    app.drag_canvas((x1, y), (x0, y));
    app.expect_selection("beta ");
    app.type_text("X");
    app.expect_text("alpha Xgamma\n");
}

/// 双击选中一个词；再敲字替换它。
fn double_click_selects_word(app: &mut E2eApp) {
    app.seed_str("dbl.md", "one two three\n中文词语 结尾\n");
    app.open("dbl.md");
    let (x, y) = anchor_xy(app, 4);
    app.double_click_canvas(x + 3.0, y);
    app.expect_selection("two");
    app.type_text("2");
    // 中文按连续的字成词（「中文词语」在字节 15）。
    let (x, y) = anchor_xy(app, 15);
    app.double_click_canvas(x + 3.0, y);
    app.expect_selection("中文词语");
    app.expect_text("one 2 three\n中文词语 结尾\n");
}

/// Shift+方向键与 Shift+点击以现有光标为锚点扩展选区。
fn shift_extends_selection(app: &mut E2eApp) {
    app.seed_str("shift.md", "line one\nline two\n");
    app.open("shift.md");
    // 光标放在第二行行首（字节 9）。
    let (x, _) = anchor_xy(app, 9);
    let (_, y2) = anchor_xy(app, 12);
    app.click_canvas(x, y2);
    app.expect_caret(2, 1);

    // Shift+↑：选到上一行行首。
    app.press("shift-up");
    app.expect_selection("line one\n");
    // Shift+→ 把头往右挪；头在选区左端，所以是从左边收缩。
    app.press("shift-right shift-right");
    app.expect_selection("ne one\n");
    // Shift+← 把头挪回去。
    app.press("shift-left shift-left shift-left shift-left");
    app.expect_selection("line one\n");

    // Shift+点击第一行中间：锚点不动（第二行行首），选区是锚点到点击处。
    let (_, y1) = anchor_xy(app, 3);
    app.click_canvas_with(x + 40.0, y1, Modifiers { shift: true, ..Default::default() });
    app.expect_ui("one selection ending at the anchor", "selection ends with a newline", |ui| {
        ui.selections == 1 && ui.selected.ends_with('\n') && ui.selected.len() < 9
    });
}

/// Cmd（macOS）/ Ctrl 是行与文档边界，Option / Alt 是按词移动；Shift 一并扩展选区。
/// 回归：此前这些组合在所见即所得里被整个忽略。
fn modified_arrows(app: &mut E2eApp) {
    // 字节：foo0 bar4 ,7 ␣8 baz9 ⏎12 第13 二16 行19 ␣22 你22 好25 ␣28 世28 界31 ⏎34
    app.seed_str("nav.md", "foo bar, baz\n第二行 你好 世界\n");
    app.open("nav.md");
    app.click_byte(4, 0.2);
    app.expect_caret(1, 5);

    // Option+→：下一个词尾；标点单独一步；再跳过空格到下一个词尾。
    app.press("alt-right");
    app.expect_caret(1, 8);
    app.press("alt-right");
    app.expect_caret(1, 9);
    app.press("alt-right");
    app.expect_caret(1, 13);
    // Option+←：回到上一个词首。
    app.press("alt-left");
    app.expect_caret(1, 10);

    // ⌘+→ 行尾、⌘+← 行首。
    app.press("cmd-right");
    app.expect_caret(1, 13);
    app.press("cmd-left");
    app.expect_caret(1, 1);
    // Shift+⌘+→：选到行尾。
    app.press("shift-cmd-right");
    app.expect_selection("foo bar, baz");

    // ⌘↓ 文尾（文档以换行结尾，光标停在末尾的空行）、⌘↑ 文首。
    app.press("cmd-down");
    app.expect_caret(3, 1);
    app.press("cmd-up");
    app.expect_caret(1, 1);

    // 中文一次一个字。
    app.click_byte(25, 0.2);
    app.expect_caret(2, 6);
    app.press("alt-right");
    app.expect_caret(2, 7);
    app.press("alt-left alt-left");
    app.expect_caret(2, 5);
}
