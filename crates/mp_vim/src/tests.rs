use crate::*;
use mt_core::document::{Document, Encoding};
use mt_core::selection::Selection;

fn c(ch: char) -> VimKey {
    VimKey::Char(ch)
}

fn feed(state: &mut VimState, keys: &[VimKey]) -> Option<VimCommand> {
    let mut last = None;
    for k in keys {
        match try_parse_command(state, k) {
            ParseResult::Pending(s) => *state = s,
            ParseResult::Ready { state: s, cmd } => {
                *state = s;
                last = Some(cmd);
            }
            ParseResult::Ignored => {}
        }
    }
    last
}

#[test]
fn state_defaults_and_composing_guard() {
    let mut s = VimState::new(false);
    assert!(!s.is_parser_active());
    s.set_enabled(true);
    assert!(s.is_parser_active());
    s.set_composing(true);
    assert!(!s.is_parser_active());
    s.set_composing(false);
    s.mode = VimMode::Insert;
    assert!(!s.is_parser_active());
}

#[test]
fn parser_counts_operators_and_text_objects() {
    let mut s = VimState::new(true);
    for _ in 0..5 {
        feed(&mut s, &[c('9')]);
    }
    assert_eq!(s.pending, PendingBuffer::Count(MAX_COUNT));
    feed(&mut s, &[VimKey::Special(SpecialKey::Escape)]);
    assert_eq!(s.pending, PendingBuffer::Idle);

    assert_eq!(
        feed(&mut s, &[c('3'), c('d'), c('w')]),
        Some(VimCommand::OperatorMotion {
            op: Operator::Delete,
            count: 3,
            motion: Motion::WordForward,
            find_char: None
        })
    );
    assert_eq!(
        feed(&mut s, &[c('d'), c('3'), c('w')]),
        Some(VimCommand::OperatorMotion {
            op: Operator::Delete,
            count: 3,
            motion: Motion::WordForward,
            find_char: None
        })
    );
    assert_eq!(
        feed(&mut s, &[c('c'), c('i'), c('w')]),
        Some(VimCommand::OperatorTextObject {
            op: Operator::Change,
            count: 1,
            obj: TextObject::Word,
            modifier: ObjectModifier::Inner
        })
    );
    assert_eq!(
        feed(&mut s, &[c('c'), c('a'), c('(')]),
        Some(VimCommand::OperatorTextObject {
            op: Operator::Change,
            count: 1,
            obj: TextObject::Paren,
            modifier: ObjectModifier::Around
        })
    );
    assert_eq!(
        feed(&mut s, &[c('d'), c('d')]),
        Some(VimCommand::OperatorLine {
            op: Operator::Delete,
            count: 1
        })
    );
}

#[test]
fn parser_ex_and_pending_serialization() {
    let mut s = VimState::new(true);
    feed(&mut s, &[c('3'), c('d')]);
    assert_eq!(serialize_pending(&s), "3d");
    feed(&mut s, &[VimKey::Special(SpecialKey::Escape), c(':'), c('w'), c('q')]);
    assert_eq!(serialize_pending(&s), ":wq");
    let cmd = feed(&mut s, &[VimKey::Special(SpecialKey::Enter)]);
    assert_eq!(cmd, Some(VimCommand::Ex(ExCmd::WriteQuit)));
    assert_eq!(parse_ex_text("b3"), Ok(ExCmd::Buffer { index: 3 }));
    assert_eq!(parse_ex_text("e notes"), Ok(ExCmd::Edit { path: "notes".into() }));
    assert!(parse_ex_text("unknown").is_err());
}

#[test]
fn motions_and_text_objects_on_rope() {
    let doc = Document::from_content("hello world\nfoo (bar) baz", None, Encoding::Utf8);
    let r = motion_range(doc.rope(), 0, Motion::WordForward, 2, None, None);
    assert_eq!(r.to, 12);

    let f = motion_range(doc.rope(), 12, Motion::FindChar, 1, Some(')'), None);
    assert_eq!(f.to, 20);

    let obj = text_object_range(doc.rope(), 18, TextObject::Paren, ObjectModifier::Inner);
    assert_eq!(obj, Some((17, 20)));

    let word = text_object_range(doc.rope(), 13, TextObject::Word, ObjectModifier::Inner);
    assert_eq!(word, Some((12, 15)));
}

#[test]
fn operators_delete_change_paste_and_visual_block() {
    let mut doc = Document::from_content("hello world\nsecond line", None, Encoding::Utf8);
    let mut state = VimState::new(true);
    let sel = Selection::single(0);

    let cmd = feed(&mut state, &[c('d'), c('w')]).unwrap();
    let out = execute_command(&state, &doc, &sel, &cmd, None);
    assert_eq!(out.register_update.as_ref().unwrap().text, "hello ");
    doc.apply_edits(&out.edits);
    assert_eq!(doc.text_normalized(), "world\nsecond line");
    state.register = out.register_update;

    let paste = feed(&mut state, &[c('P')]).unwrap();
    let out_p = execute_command(&state, &doc, &Selection::single(0), &paste, None);
    doc.apply_edits(&out_p.edits);
    assert_eq!(doc.text_normalized(), "hello world\nsecond line");

    // VisualBlock multi-cursor insert
    state.mode = VimMode::VisualBlock;
    state.visual_anchor = Some(0);
    let vi = feed(&mut state, &[c('I')]).unwrap();
    let out_vi = execute_command(&state, &doc, &Selection::single(12), &vi, None);
    assert_eq!(out_vi.next_mode, Some(VimMode::Insert));
    assert_eq!(out_vi.next_selection.unwrap().len(), 2);
}
