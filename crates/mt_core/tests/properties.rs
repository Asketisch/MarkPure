//! markdown_lint 的性质测试：lint 幂等。

use mt_core::markdown_lint::{lint_markdown, LintRule};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// lint_markdown 幂等：lint(lint(x)) == lint(x)。
    #[test]
    fn prop_lint_idempotent(input in r"\S{0,40}(\n.{0,40}){0,8}") {
        let rules = [LintRule::TrimTrailingWhitespace, LintRule::EnsureFinalNewline, LintRule::CollapseExcessBlankLines];
        let (once, _) = lint_markdown(&input, &rules);
        let (twice, _) = lint_markdown(&once, &rules);
        prop_assert_eq!(once, twice);
    }
}
