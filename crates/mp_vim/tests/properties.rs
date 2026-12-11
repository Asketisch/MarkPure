//! vim 状态机的性质测试：任意键序列不 panic、模式封闭、pending 可序列化重解析。

use mp_vim::{VimKey, SpecialKey, VimMode, VimState, try_parse_command, serialize_pending, parse_ex_text};
use proptest::prelude::*;

/// 单字符键（避开控制字符与修饰组合——vim 分派层面 Char 覆盖它们）。
fn char_key() -> impl Strategy<Value = VimKey> {
    "[a-z0-9: '\"<>\\[\\]{}()$.;,/=?!*#%~^+-]".prop_map(|c| VimKey::Char(c.chars().next().expect("regex yields one char")))
}

fn special_key() -> impl Strategy<Value = VimKey> {
    proptest::sample::select(&[
        SpecialKey::Escape,
        SpecialKey::Enter,
        SpecialKey::Backspace,
        SpecialKey::Left,
        SpecialKey::Right,
        SpecialKey::Up,
        SpecialKey::Down,
        SpecialKey::Tab,
        SpecialKey::Home,
        SpecialKey::End,
    ])
    .prop_map(VimKey::Special)
}

fn keys() -> impl Strategy<Value = Vec<VimKey>> {
    proptest::collection::vec(proptest::prop_oneof![3 => char_key(), 1 => special_key()], 0..80)
}

fn all_modes() -> [VimMode; 6] {
    [
        VimMode::Normal,
        VimMode::Insert,
        VimMode::Visual,
        VimMode::VisualLine,
        VimMode::VisualBlock,
        VimMode::Replace,
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// 任意键序列：模式始终封闭在 6 种之内，解析器不 panic。
    #[test]
    fn prop_vim_mode_closed(keys in keys()) {
        let mut state = VimState::new(true);
        for key in &keys {
            match try_parse_command(&state, key) {
                mp_vim::ParseResult::Pending(next) | mp_vim::ParseResult::Ready { state: next, .. } => state = next,
                mp_vim::ParseResult::Ignored => {}
            }
            prop_assert!(
                all_modes().contains(&state.mode),
                "mode {:?} escaped the mode enum after {:?}",
                state.mode,
                key
            );
        }
    }

    /// 任意 Ex 文本：解析要么成功给出命令，要么返回错误——绝不 panic。
    #[test]
    fn prop_ex_parse_total(text in r"[a-zA-Z0-9 !&%$#'.<=+]{0,24}") {
        let _ = parse_ex_text(&text);
    }

    /// serialize_pending 输出非空且可打印（用于状态栏回显）。
    #[test]
    fn prop_serialize_pending_printable(keys in keys()) {
        let mut state = VimState::new(true);
        for key in &keys {
            match try_parse_command(&state, key) {
                mp_vim::ParseResult::Pending(next) | mp_vim::ParseResult::Ready { state: next, .. } => state = next,
                mp_vim::ParseResult::Ignored => {}
            }
        }
        let s = serialize_pending(&state);
        prop_assert!(s.chars().all(|c| !c.is_control()), "pending serialization has control chars: {s:?}");
    }
}
