//! Emoji `:shortcode:` 短代码展开（词边界校验，保护 URL 中的 `:port`）。

use mt_core::Document;

pub const DEFAULT_SHORTCODES: &[(&str, &str)] = &[
    ("expressionless", "😑"),
    ("confetti_ball", "🎊"),
    ("white_check_mark", "✅"),
    ("kissing_heart", "😘"),
    ("neutral_face", "😐"),
    ("broken_heart", "💔"),
    ("sleepy_face", "😴"),
    ("raised_hand", "✋"),
    ("point_right", "👉"),
    ("lying_face", "🤥"),
    ("thumbsdown", "👎"),
    ("heart_eyes", "😍"),
    ("sunglasses", "😎"),
    ("point_left", "👈"),
    ("point_down", "👇"),
    ("roll_eyes", "🙄"),
    ("grimacing", "😬"),
    ("thumbsup", "👍"),
    ("no_mouth", "😶"),
    ("no_entry", "⛔"),
    ("point_up", "👆"),
    ("grinning", "😀"),
    ("thinking", "🤔"),
    ("relieved", "😌"),
    ("unamused", "😒"),
    ("sparkles", "✨"),
    ("cocktail", "🍸"),
    ("pensive", "😔"),
    ("ok_hand", "👌"),
    ("warning", "⚠️"),
    ("sleepy", "😪"),
    ("rocket", "🚀"),
    ("coffee", "☕"),
    ("burger", "🍔"),
    ("banana", "🍌"),
    ("cherry", "🍒"),
    ("smile", "😄"),
    ("laugh", "😆"),
    ("blush", "😊"),
    ("smirk", "😏"),
    ("heart", "❤️"),
    ("pizza", "🍕"),
    ("apple", "🍎"),
    ("wink", "😉"),
    ("mask", "😷"),
    ("wave", "👋"),
    ("clap", "👏"),
    ("pray", "🙏"),
    ("star", "⭐"),
    ("fire", "🔥"),
    ("boom", "💥"),
    ("tada", "🎉"),
    ("beer", "🍺"),
    ("joy", "😂"),
    ("rofl", "🤣"),
    ("yum", "😋"),
    ("zap", "⚡"),
    ("tea", "🍵"),
    ("x", "❌"),
];

pub fn lookup_shortcode(name: &str) -> Option<&'static str> {
    DEFAULT_SHORTCODES
        .iter()
        .find_map(|&(k, v)| (k == name).then_some(v))
}

/// 当用户刚输入空白/回车/Tab，且紧邻其前的是 `:name:`（前一个字符非单词字符），返回 `(replace_start_char, replace_end_char, emoji)`。
pub fn match_trailing_shortcode(doc: &Document, caret_char: usize) -> Option<(usize, usize, &'static str)> {
    let caret_char = caret_char.min(doc.len_chars());
    if caret_char < 3 {
        return None;
    }
    let line = doc.char_to_line(caret_char);
    let line_start = doc.line_to_char(line);
    let before = doc.rope().slice(line_start..caret_char).to_string();
    let trimmed_before = before.strip_suffix(':')?;
    let colon_idx = trimmed_before.rfind(':')?;
    let name = &trimmed_before[colon_idx + 1..];
    if name.is_empty() {
        return None;
    }
    // 词边界校验：开头的 `:` 前面不能紧跟字母/数字/下划线（避免误伤 URL）
    if colon_idx > 0 {
        let prev_char = trimmed_before[..colon_idx].chars().next_back()?;
        if prev_char.is_alphanumeric() || prev_char == '_' || prev_char == '/' {
            return None;
        }
    }
    let emoji = lookup_shortcode(name)?;
    let prefix_chars = trimmed_before[..colon_idx].chars().count();
    let start_char = line_start + prefix_chars;
    Some((start_char, caret_char, emoji))
}
