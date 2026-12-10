//! Deep script classification: one character table answers both downstream
//! questions — which font a run needs, and how wide / breakable a character is.
//!
//! Before this module the export pipeline carried two overlapping tables:
//! `pdf::text` decided font need (and knew about the CJK extension planes),
//! `pdf::wrap` decided width and break points (and started fullwidth forms at
//! a different code point, missing the extension planes entirely). The same
//! character could therefore get two different answers depending on which
//! seam asked. Both tables now sit behind this single interface; font loading,
//! run splitting and wrapping are implementations behind it, never callers of
//! a duplicate table.

/// The single source of truth: is `ch` a wide, CJK-script character?
///
/// The range set is the union of the two historical tables. Fullwidth forms
/// start at `FF00` here (the older wrap table's lower bound) so that both old
/// answers are preserved, and the CJK extension B–F planes plus the
/// compatibility supplement are included so font need and width can never
/// disagree about them again.
fn classify(ch: char) -> CharClass {
    let cjk = matches!(
        ch,
        '\u{1100}'..='\u{115F}'   // hangul jamo
        | '\u{2E80}'..='\u{A4CF}'  // radicals / punctuation / kana / han
        | '\u{AC00}'..='\u{D7A3}'  // hangul syllables
        | '\u{F900}'..='\u{FAFF}'  // compatibility ideographs
        | '\u{FE30}'..='\u{FE4F}'  // compatibility forms
        | '\u{FF00}'..='\u{FF60}'  // fullwidth forms / punctuation
        | '\u{FFE0}'..='\u{FFE6}'  // fullwidth symbols
        | '\u{20000}'..='\u{2A6DF}' // CJK extension B
        | '\u{2A700}'..='\u{2EBEF}' // CJK extension C-F
        | '\u{2F800}'..='\u{2FA1F}' // compatibility supplement
    );
    CharClass { cjk, wide: cjk }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CharClass {
    cjk: bool,
    wide: bool,
}

/// Which font a run containing `ch` needs.
pub(crate) fn needs_cjk_font(ch: char) -> bool {
    classify(ch).cjk
}

/// Is `ch` a fullwidth character (approximately two halfwidth units)?
pub(crate) fn is_fullwidth(ch: char) -> bool {
    classify(ch).wide
}

/// Width of `ch` in halfwidth units: fullwidth 2, otherwise 1.
pub(crate) fn char_units(ch: char) -> usize {
    if is_fullwidth(ch) { 2 } else { 1 }
}

/// Does any character in `text` require the CJK font? This is the probe the
/// document composer used to perform inline; it now lives behind the seam.
pub(crate) fn any_cjk(text: &str) -> bool {
    text.chars().any(needs_cjk_font)
}

/// A contiguous same-script run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run<'a> {
    pub(crate) text: &'a str,
    pub(crate) cjk: bool,
}

/// Split `text` into runs of uniform script.
pub(crate) fn split_runs(text: &str) -> Vec<Run<'_>> {
    let mut runs: Vec<Run<'_>> = Vec::new();
    let mut start = 0usize;
    let mut current: Option<bool> = None;

    for (idx, ch) in text.char_indices() {
        let is_cjk = needs_cjk_font(ch);
        match current {
            Some(prev) if prev == is_cjk => {}
            Some(prev) => {
                runs.push(Run { text: &text[start..idx], cjk: prev });
                start = idx;
                current = Some(is_cjk);
            }
            None => current = Some(is_cjk),
        }
    }
    if let Some(is_cjk) = current {
        runs.push(Run { text: &text[start..], cjk: is_cjk });
    }
    runs
}

/// Wrap `text` within `max_chars` width units. Prefer breaking at spaces;
/// fullwidth (CJK) text may break at any character boundary; a long unbroken
/// halfwidth word overflows rather than being split.
pub(crate) fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let total_units: usize = text.chars().map(char_units).sum();
    if total_units <= max_chars {
        return vec![text.to_string()];
    }

    let mut lines = Vec::new();
    let mut current = String::new();
    let mut unit_count = 0;

    for ch in text.chars() {
        if ch == '\n' {
            lines.push(std::mem::take(&mut current));
            unit_count = 0;
            continue;
        }
        if unit_count >= max_chars {
            if ch == ' ' {
                lines.push(std::mem::take(&mut current));
                unit_count = 0;
                continue;
            }
            if is_fullwidth(ch) {
                lines.push(std::mem::take(&mut current));
                current.push(ch);
                unit_count = char_units(ch);
                continue;
            }
            // long halfwidth word: keep the historical overflow behaviour
        }
        current.push(ch);
        unit_count += char_units(ch);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_not_cjk() {
        for ch in "Hello, world! 123".chars() {
            assert!(!needs_cjk_font(ch), "{ch} should not need a CJK font");
        }
    }

    #[test]
    fn han_kana_hangul_need_cjk() {
        for ch in "中文日本語한국　「」".chars() {
            assert!(needs_cjk_font(ch), "{ch} should need a CJK font");
        }
    }

    #[test]
    fn splits_mixed_script_into_runs() {
        let runs = split_runs("Hello 中文 world");
        assert_eq!(runs.len(), 3, "{runs:?}");
        assert_eq!(runs[0].text, "Hello ");
        assert!(!runs[0].cjk);
        assert_eq!(runs[1].text, "中文");
        assert!(runs[1].cjk);
        assert_eq!(runs[2].text, " world");
        assert!(!runs[2].cjk);
    }

    #[test]
    fn pure_text_is_a_single_run() {
        let runs = split_runs("Hello world");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "Hello world");
        assert!(!runs[0].cjk);
        let runs = split_runs("纯中文");
        assert_eq!(runs.len(), 1);
        assert!(runs[0].cjk);
    }

    #[test]
    fn empty_text_produces_no_runs() {
        assert!(split_runs("").is_empty());
    }

    // Cross-check: extension B must give one consistent answer to both
    // downstream questions — font need and width. The old tables disagreed
    // (font need said yes, width said 1).
    #[test]
    fn extension_b_font_need_and_width_agree() {
        let ext_b = '\u{20000}';
        assert!(needs_cjk_font(ext_b));
        assert!(is_fullwidth(ext_b));
        assert_eq!(char_units(ext_b), 2);
        assert_eq!(char_units('汉'), char_units(ext_b));
    }

    #[test]
    fn wraps_at_space() {
        // max_chars=2: "aa " fills exactly 2 units; next word starts a line.
        assert_eq!(wrap_text("aa bb cc dd", 2), vec!["aa", "bb", "cc", "dd"]);
    }

    #[test]
    fn single_line_when_fits() {
        assert_eq!(wrap_text("short", 20), vec!["short"]);
    }

    #[test]
    fn wraps_cjk_without_spaces() {
        let cjk: String = std::iter::repeat_n('汉', 50).collect();
        let out = wrap_text(&cjk, 20);
        assert!(out.len() >= 2, "expected multiple lines, got {}", out.len());
        for line in &out {
            let units: usize = line.chars().map(char_units).sum();
            assert!(units <= 20, "line overflows width: {line:?}");
        }
    }

    #[test]
    fn long_ascii_word_overflows_rather_than_splits() {
        let out = wrap_text("abcdefghij short", 4);
        assert_eq!(out.first().map(String::as_str), Some("abcdefghij"));
    }
}
