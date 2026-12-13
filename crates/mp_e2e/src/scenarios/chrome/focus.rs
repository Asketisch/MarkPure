//! 焦点归属：文本框里的编辑快捷键归文本框自己；源码模式下选区与撤销以哪一侧为准。

use super::close_welcome;
use crate::support::app::E2eApp;

/// 查找栏两个输入框里的文字。
fn find_inputs(app: &mut E2eApp) -> (String, String) {
    let entity = app.entity.clone();
    app.with_raw(|_, cx| {
        let win = entity.read(cx);
        (win.find_input.read(cx).value().to_string(), win.replace_input.read(cx).value().to_string())
    })
}

/// 源码编辑器里的全文。
fn source_text(app: &mut E2eApp) -> String {
    let entity = app.entity.clone();
    app.with_raw(|_, cx| entity.read(cx).source_editor.read(cx).value().to_string())
}

/// 源码编辑器里选中的文字。
fn source_selection(app: &mut E2eApp) -> String {
    let entity = app.entity.clone();
    app.with_raw(|_, cx| {
        let state = entity.read(cx).source_editor.read(cx);
        let (range, _) = state.selections().first().cloned().unwrap_or((0..0, false));
        state.value().chars().skip(range.start).take(range.end - range.start).collect()
    })
}

/// 文本框里的编辑快捷键归文本框自己：⌘A / ⌘C / ⌘V / ⌘Z 作用在输入框上，文档不受影响。
/// 回归：这些快捷键同时被文档的全选 / 复制 / 粘贴 / 撤销截走——在查找框里按 ⌘A 全选的
/// 是整篇文档，按 ⌘C 复制走的是文档选区，按 ⌘V 往文档里也粘了一份。
pub(super) fn text_field_shortcuts(app: &mut E2eApp) {
    close_welcome(app);
    app.seed_str("tf.md", "one two\n");
    app.open("tf.md");
    app.accel("edit.find");
    app.type_into_focused("alpha");
    app.press("cmd-a");
    app.press("cmd-c");
    app.step("⌘C copies the find query, not the document", |app| {
        let got = app.clipboard_text();
        if got.as_deref() != Some("alpha") {
            app.trace.fail("剪贴板 = \"alpha\"（查找框里的文字）", format!("剪贴板 = {got:?}"));
        }
    });
    // ⌘V 粘进替换框；⌘Z 撤销的是输入框里的输入。文档自始至终没动。
    app.click("replace-field");
    app.press("cmd-v");
    app.step("⌘V pastes into the replace box", |app| {
        let (_, replace) = find_inputs(app);
        if replace != "alpha" {
            app.trace.fail("替换框 = \"alpha\"", format!("替换框 = {replace:?}"));
        }
    });
    app.expect_text("one two\n");
    app.press("cmd-z");
    app.step("⌘Z undoes the paste in the text box", |app| {
        let (_, replace) = find_inputs(app);
        if !replace.is_empty() {
            app.trace.fail("替换框回到空", format!("替换框 = {replace:?}"));
        }
    });
    app.expect_text("one two\n");
    app.expect_dirty(false);
    // 关掉查找栏后文档的撤销照样可用：此时没有文本框持有焦点。
    app.press("escape");
    app.click_byte(0, 0.1);
    app.expect_caret(1, 1);
    app.type_text("X");
    app.expect_text("Xone two\n");
    app.accel("edit.undo");
    app.expect_text("one two\n");
}

/// 源码模式：选区以源码区为准——工具栏的格式化作用在源码里选中的文字上，源码区立刻
/// 显示结果；撤销走文档的撤销树（源码区的每一步也在里面），刚撤销掉格式的词重新选中。
/// 回归：在源码区选中一个词再点「加粗」，加粗落在进入源码模式之前光标的位置，源码区
/// 还停在改动前的文字上；⌘Z 走的是源码编辑器自己的历史，里面没有工具栏那一步，按了
/// 没反应。
pub(super) fn source_pane_drives_formatting(app: &mut E2eApp) {
    close_welcome(app);
    app.seed_str("sp.md", "alpha beta\n");
    app.open("sp.md");
    // 进入源码模式之前，所见即所得里的光标留在文首。
    app.click_byte(0, 0.1);
    app.expect_caret(1, 1);
    app.accel("view.source_mode");
    app.expect_visible("source-editor");
    // 切到源码模式，键盘焦点直接落在源码区：不用点，直接用键盘按词移动选中 `beta`。
    app.press("alt-right alt-right");
    app.press("shift-alt-left");
    app.step("source selection is beta", |app| {
        let picked = source_selection(app);
        if picked != "beta" {
            app.trace.fail("源码选区 = beta", format!("源码选区 = {picked:?}"));
        }
    });
    // 点工具栏的「加粗」：落在源码区的选区上，源码区立刻显示结果。
    app.click("ft-b-hit");
    app.expect_text("alpha **beta**\n");
    app.step("source pane shows the edit at once", |app| {
        let shown = source_text(app);
        if shown != "alpha **beta**\n" {
            app.trace.fail("源码区 = alpha **beta**", format!("源码区 = {shown:?}"));
        }
    });
    // ⌘Z：文档与源码区一起回到加粗之前，刚撤销掉格式的那个词重新选中。
    app.press("cmd-z");
    app.expect_text("alpha beta\n");
    app.step("undo reaches the source pane and reselects the word", |app| {
        let (shown, picked) = (source_text(app), source_selection(app));
        if shown != "alpha beta\n" || picked != "beta" {
            app.trace.fail("源码区 = alpha beta，选中 beta", format!("源码区 = {shown:?}，选区 = {picked:?}"));
        }
    });
    // 工具栏的撤销按钮同样走文档的撤销树。
    app.click("ft-b-hit");
    app.expect_text("alpha **beta**\n");
    app.click("ft-undo-hit");
    app.expect_text("alpha beta\n");

    // 在源码区里打字：文档跟着改；⌘Z 撤掉这一笔，重做再回来。
    app.press("end");
    app.type_in_source("!");
    app.expect_text("alpha beta!\n");
    app.press("cmd-z");
    app.expect_text("alpha beta\n");
    app.accel("edit.redo");
    app.expect_text("alpha beta!\n");

    // 离开源码模式：源码区不再绘制，焦点回到所见即所得编辑区，直接打字落在光标处。
    app.accel("view.source_mode");
    app.expect_hidden("source-editor");
    app.type_text("?");
    app.expect_text("alpha beta!?\n");
}
