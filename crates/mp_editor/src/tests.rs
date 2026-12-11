//! `mp_editor` 端到端无头集成测试：覆盖实时 Markdown 编辑、Emoji 短代码、多光标/列选、块移动、UndoTree、Lint 保存、Wiki 反链与工作区两步替换。

use crate::autocomplete::{apply_quick_insert, expand_snippet_template, wikilink_candidates};
use crate::block_ops::{MoveDir, apply_table_op, move_active_block, update_image_attrs};
use crate::live_ops::{
    LinePrefixKind, insert_inline_text, smart_enter, smart_tab, toggle_heading, toggle_inline_wrap,
    toggle_line_prefix,
};
use crate::multi_cursor::{
    apply_column_selection, clear_multi_cursor, copy_as_html, select_all_matches,
    select_next_match, undo_last_cursor,
};
use crate::session::TabSession;
use crate::workspace::WorkspaceHub;
use markdown::TableOpType;
use markdown::ast::ImageAlign;
use mt_core::config::AppConfig;
use mt_core::selection::{ColumnLineSample, MAX_CURSORS, Selection};
use mt_core::theme::builtin_theme;
use mt_core::Document;
use search::SearchOptions;
use tempfile::tempdir;

#[test]
fn test_editing_smart_enter_checkbox_and_table_tab() {
    let mut tab = TabSession::new_untitled("t1", false, 100);
    insert_inline_text(&mut tab, "- [ ] task1", 200);
    assert_eq!(tab.document.text_normalized(), "- [ ] task1");
    smart_enter(&mut tab, 1500);
    assert_eq!(tab.document.text_normalized(), "- [ ] task1\n- [ ] ");
    // 空任务行再按回车自动退出任务列表
    smart_enter(&mut tab, 2800);
    assert_eq!(tab.document.text_normalized(), "- [ ] task1\n");

    // 表格内 Tab 跳到下一单元格
    let mut tbl = TabSession::from_document(
        "t2",
        Document::from_content("| A | B |\n| --- | --- |\n| 1 | 2 |", None, mt_core::document::Encoding::Utf8),
        false,
        100,
    );
    tbl.selection = Selection::single(2);
    smart_tab(&mut tbl, false, true, 2, 200);
    assert!(tbl.selection.primary_position().unwrap() > 2);
}

#[test]
fn test_emoji_shortcode_word_boundary_and_url_safety() {
    let mut tab = TabSession::new_untitled("e1", false, 100);
    for ch in "hi :smile:".chars() {
        insert_inline_text(&mut tab, &ch.to_string(), 200);
    }
    insert_inline_text(&mut tab, " ", 300);
    assert_eq!(tab.document.text_normalized(), "hi 😄");

    let mut url_tab = TabSession::new_untitled("e2", false, 100);
    for ch in "https://example.com/:smile:".chars() {
        insert_inline_text(&mut url_tab, &ch.to_string(), 200);
    }
    insert_inline_text(&mut url_tab, " ", 300);
    assert_eq!(url_tab.document.text_normalized(), "https://example.com/:smile: ");
}

#[test]
fn test_move_block_heading_wrap_table_op_and_image_attrs() {
    let mut tab = TabSession::from_document(
        "m1",
        Document::from_content("First block\n\nSecond block\n", None, mt_core::document::Encoding::Utf8),
        false,
        100,
    );
    tab.selection = Selection::single(15); // "Second block"
    assert!(move_active_block(&mut tab, MoveDir::Up, 1500));
    assert!(tab.document.text_normalized().starts_with("Second block"));

    tab.selection = Selection {
        ranges: vec![mt_core::selection::SelectionRange::new(0, 6)],
        primary_index: 0,
    };
    toggle_inline_wrap(&mut tab, "**", 2600);
    assert!(tab.document.text_normalized().starts_with("**Second**"));

    tab.selection = Selection::single(2);
    toggle_heading(&mut tab, 2, 3700);
    assert!(tab.document.text_normalized().starts_with("## "));
    toggle_line_prefix(&mut tab, LinePrefixKind::Blockquote, 4800);
    assert!(tab.document.text_normalized().starts_with("> ## "));

    // 表格删除/增加行与图片尺寸属性更新
    let mut tt = TabSession::from_document(
        "tbl",
        Document::from_content("| A | B |\n| --- | --- |\n| 1 | 2 |\n\n![alt](a.png)\n", None, mt_core::document::Encoding::Utf8),
        false,
        100,
    );
    let tr = tt.parsed.ranges[0].clone();
    assert!(apply_table_op(&mut tt, tr, &TableOpType::InsertRowAfter { row_idx: 0 }, 200));
    assert_eq!(tt.document.text_normalized().lines().filter(|l| l.starts_with("| ")).count(), 4);

    tt.ensure_parsed();
    let p_start = tt.document.text_normalized().find("![alt]").unwrap();
    let p_end = p_start + "![alt](a.png)".len();
    assert!(update_image_attrs(&mut tt, p_start..p_end, Some(320.0), ImageAlign::Center, false, 300));
    assert!(tt.document.text_normalized().contains("![alt](a.png){width=320 align=center}"));
}

#[test]
fn test_multicursor_column_select_undo_tree_and_quick_insert() {
    let mut tab = TabSession::from_document(
        "mc",
        Document::from_content("foo bar foo baz foo", None, mt_core::document::Encoding::Utf8),
        false,
        100,
    );
    tab.selection = Selection::single(1);
    select_next_match(&mut tab); // 首次选中当前词 "foo"
    select_next_match(&mut tab); // 追加下一处 "foo"
    assert_eq!(tab.selection.len(), 2);
    assert!(undo_last_cursor(&mut tab));
    assert_eq!(tab.selection.len(), 1);
    select_all_matches(&mut tab);
    assert_eq!(tab.selection.len(), 3);
    assert!(tab.selection.len() <= MAX_CURSORS);
    insert_inline_text(&mut tab, "qux", 1500);
    assert_eq!(tab.document.text_normalized(), "qux bar qux baz qux");
    clear_multi_cursor(&mut tab);
    assert_eq!(tab.selection.len(), 1);

    // 撤销恢复
    assert!(tab.undo());
    assert_eq!(tab.document.text_normalized(), "foo bar foo baz foo");

    // 列选择跳过原子块
    let samples = vec![
        ColumnLineSample { left_char: 0, right_char: 3, inside_atomic_block: false },
        ColumnLineSample { left_char: 4, right_char: 7, inside_atomic_block: true },
        ColumnLineSample { left_char: 8, right_char: 11, inside_atomic_block: false },
    ];
    apply_column_selection(&mut tab, &samples);
    assert_eq!(tab.selection.len(), 2);
    assert!(copy_as_html(&tab).contains("foo"));

    // Quick insert + Snippet
    let mut qt = TabSession::new_untitled("qt", false, 100);
    assert!(apply_quick_insert(&mut qt, "mermaid", None, 200));
    assert!(qt.document.text_normalized().contains("flowchart TD"));
    let expanded = expand_snippet_template("Today is {{date}} {{time}} {{uuid}}", 1_700_000_000);
    assert!(!expanded.contains("{{date}}"));
}

#[test]
fn test_workspace_lint_on_save_backlinks_tags_theme_and_replace() {
    let dir = tempdir().unwrap();
    let root_path = dir.path().to_path_buf();
    let note_a = root_path.join("alpha.md");
    let note_b = root_path.join("beta.md");
    std::fs::write(&note_a, "# Alpha\n\n#rust #纯Rust\n\nLink to [[beta|B]]\n").unwrap();
    std::fs::write(&note_b, "Body line   \n\n\n\nEnd").unwrap();

    // Lint on save + atomic write
    let mut cfg = AppConfig::default();
    cfg.editor.lint_on_save = true;
    cfg.add_workspace_root(root_path.to_str().unwrap()).unwrap();
    let mut tab_b = TabSession::open_path("b", &note_b, false, 100).unwrap();
    let report = tab_b.save(&cfg, 200).unwrap().unwrap();
    assert!(report.trimmed_lines >= 1);
    let saved = std::fs::read_to_string(&note_b).unwrap();
    assert_eq!(saved, "Body line\n\n\nEnd\n");

    // WorkspaceHub 索引：标签聚合、Wiki 反链、两步替换预览与执行、工作区主题 CSS
    std::fs::create_dir_all(root_path.join(".markpure/styles")).unwrap();
    std::fs::write(root_path.join(".markpure/styles/custom.css"), ":root { --accent-color: #123456; }").unwrap();

    let mut hub = WorkspaceHub::default();
    hub.sync_roots(cfg.workspace_roots(), 4, false);
    assert!(hub.tags.contains_key("rust"));
    assert!(hub.tags.contains_key("纯Rust"));
    let bl = hub.find_backlinks(note_b.to_str().unwrap());
    assert_eq!(bl.len(), 1);
    assert_eq!(bl[0].alias.as_deref(), Some("B"));

    let cands = wikilink_candidates(&hub.all_files, "alp");
    assert_eq!(cands[0].0, "alpha");

    let custom_theme = hub.resolve_workspace_theme(Some(root_path.to_str().unwrap()), &builtin_theme(cfg.theme).colors);
    assert_eq!(custom_theme.accent, "#123456");

    let s_opts = SearchOptions { case_sensitive: false, whole_word: false, use_regex: false, max_depth: Some(4) };
    let previews = hub.preview_workspace_replace(&cfg, true, "Body line", "Clean line", &s_opts).unwrap();
    assert_eq!(previews.len(), 1);
    let summary = hub.execute_workspace_replace(&cfg, true, "Body line", "Clean line", &s_opts).unwrap();
    assert_eq!(summary.total_replacements, 1);
    assert!(std::fs::read_to_string(&note_b).unwrap().starts_with("Clean line"));
}

#[test]
fn test_vim_dispatch_and_live_reveal_override() {
    use mp_vim::VimKey;
    let mut tab = TabSession::from_document(
        "vim",
        Document::from_content("hello **world** text\n", None, mt_core::document::Encoding::Utf8),
        false,
        100,
    );
    tab.selection = Selection::single(9);
    // 光标落在 **world** 内应触发现场语法展开
    let ov = tab.live_override_for_caret().expect("live override");
    if let markdown::ast::MdBlock::Paragraph(ic) = ov.block {
        assert!(ic.text.contains("**"));
    } else {
        panic!("expected revealed paragraph");
    }

    // Vim Normal: dw 删除单词 "worl" / "world" 等，随后 u 撤销
    let out_d = tab.dispatch_vim_key(VimKey::Char('d'), true, 200);
    assert!(out_d.handled);
    let out_w = tab.dispatch_vim_key(VimKey::Char('w'), true, 300);
    assert!(out_w.handled);
    assert_ne!(tab.document.text_normalized(), "hello **world** text\n");
    let out_u = tab.dispatch_vim_key(VimKey::Char('u'), true, 1500);
    assert!(out_u.trigger_undo);
    assert_eq!(tab.document.text_normalized(), "hello **world** text\n");
}

/// 软换行渲染语义：
/// - `soft_breaks=false`（严格模式）：展示文本含可见的 ↵ 符号，且带
///   `soft_break` 样式——所见即所得里换行不再是一个看不见的空格；
/// - `soft_breaks=true`：软换行当真实换行渲染；
/// - `set_soft_breaks` 切换后必须强制重解析（旧实现只改配置，已开
///   标签永远沿用旧解析，开关不生效）。
#[test]
fn soft_break_rendering_and_live_toggle() {
    let md = "第一行\n第二行\n";

    // 严格模式：软换行 → 可见 ↵ + 空格。
    let doc = markdown::ast::parse_document(md, false);
    let markdown::ast::MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("paragraph") };
    assert!(c.text.contains('↵'), "严格模式应有可见换行符号: {:?}", c.text);
    assert!(
        c.runs.iter().any(|r| r.style.soft_break),
        "↵ 应带 soft_break 样式"
    );

    // 软换行模式：当真实换行渲染。
    let doc = markdown::ast::parse_document(md, true);
    let markdown::ast::MdBlock::Paragraph(c) = &doc.blocks[0] else { panic!("paragraph") };
    assert!(c.text.contains('\n') && !c.text.contains('↵'), "软换行模式应是真实换行: {:?}", c.text);

    // 开关即时生效：set_soft_breaks 后 ensure_parsed 必须重跑。
    let mut tab = TabSession::from_document(
        "t",
        Document::from_content(md, None, mt_core::document::Encoding::Utf8),
        false,
        0,
    );
    let _ = tab.ensure_parsed();
    tab.set_soft_breaks(true);
    let text = &tab.ensure_parsed().blocks[0];
    let markdown::ast::MdBlock::Paragraph(c) = text else { panic!("paragraph") };
    assert!(!c.text.contains('↵'), "切换后应按新模式重解析: {:?}", c.text);
    tab.set_soft_breaks(false);
    let text = &tab.ensure_parsed().blocks[0];
    let markdown::ast::MdBlock::Paragraph(c) = text else { panic!("paragraph") };
    assert!(c.text.contains('↵'), "切回应恢复可见符号: {:?}", c.text);
}
