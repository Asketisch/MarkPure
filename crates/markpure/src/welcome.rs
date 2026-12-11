//! 欢迎文档加载器：三语「能力图鉴」以独立 .md 资源存放于 welcome/ 目录，
//! 编译期 include_str! 内嵌进二进制（保持零外部资源依赖）。
//! 语法示例必须与 mp_typeset/markdown 实际渲染能力一致，由 seam 测试
//! `welcome_gallery_covers_all_capabilities` 守住。

/// 按 locale 返回默认欢迎文档（完整展示全部 Markdown 语法与附加能力）。
pub fn welcome_document(locale: &str) -> &'static str {
    match locale {
        "zh-CN" => include_str!("welcome/zh.md"),
        "ja" => include_str!("welcome/ja.md"),
        _ => include_str!("welcome/en.md"),
    }
}

#[cfg(test)]
mod tests {
    use super::welcome_document;
    use markdown::ast::{parse_document, CalloutKind, MdBlock};

    /// 收集 callout、mermaid、数学块，验证图鉴的渲染覆盖面。
    fn gallery_signature(locale: &str) -> (usize, Vec<String>, usize) {
        let doc = parse_document(welcome_document(locale), false);
        let mut callouts = 0;
        let mut mermaids = Vec::new();
        let mut math_blocks = 0;
        for b in &doc.blocks {
            match b {
                MdBlock::BlockQuote { kind: Some(k), .. } => match k {
                    CalloutKind::Note | CalloutKind::Tip | CalloutKind::Important
                    | CalloutKind::Warning | CalloutKind::Caution => callouts += 1,
                },
                MdBlock::CodeBlock { code, is_mermaid: true, .. } => {
                    let kind = code
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty() && !l.starts_with("%%"))
                        .unwrap_or("")
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    mermaids.push(kind);
                }
                MdBlock::MathBlock { .. } => math_blocks += 1,
                _ => {}
            }
        }
        (callouts, mermaids, math_blocks)
    }

    #[test]
    fn welcome_document_is_locale_specific_and_non_empty() {
        let zh = welcome_document("zh-CN");
        let en = welcome_document("en");
        let ja = welcome_document("ja");
        assert!(zh.starts_with("---\ntitle: 欢迎使用 MarkPure"));
        assert!(en.starts_with("---\ntitle: Welcome to MarkPure"));
        assert!(ja.starts_with("---\ntitle: MarkPure へようこそ"));
        assert_ne!(zh, en);
        assert_ne!(en, ja);
    }

    #[test]
    fn welcome_gallery_covers_all_capabilities() {
        for locale in ["zh-CN", "en", "ja"] {
            let doc = parse_document(welcome_document(locale), false);
            let has = |p: &dyn Fn(&MdBlock) -> bool| doc.blocks.iter().any(|x| p(x));

            // 五种 callout 与全部 8 类纯 Rust 矢量 Mermaid 图型、≥3 个数学块。
            let (callouts, mermaids, math_blocks) = gallery_signature(locale);
            assert_eq!(callouts, 5, "{locale}: callout 种类");
            for kind in ["flowchart", "sequencediagram", "classdiagram", "erdiagram", "gantt", "pie", "mindmap", "gitgraph"] {
                assert!(mermaids.iter().any(|m| m.starts_with(kind)), "{locale}: 缺 Mermaid {kind}");
            }
            assert!(math_blocks >= 3, "{locale}: 数学块");

            assert!(has(&|x| matches!(x, MdBlock::TocPlaceholder(_))), "{locale}: [TOC]");
            assert!(has(&|x| matches!(x, MdBlock::Frontmatter { .. })), "{locale}: frontmatter");
            assert!(has(&|x| matches!(x, MdBlock::ThematicBreak(_))), "{locale}: 分隔线");
            assert!(has(&|x| matches!(x, MdBlock::FootnoteDef { .. })), "{locale}: 脚注定义");
            assert!(has(&|x| matches!(x, MdBlock::Table { .. })), "{locale}: 表格");
            assert!(has(&|x| matches!(x, MdBlock::CodeBlock { is_mermaid: false, lang: Some(_), .. })), "{locale}: 高亮代码块");
            assert!(
                (1..=6).all(|lv| has(&|x| matches!(x, MdBlock::Heading { level, .. } if u8::from(*level) == lv))),
                "{locale}: 标题层级"
            );
            assert!(
                has(&|x| matches!(x, MdBlock::List { ordered_start: Some(_), .. })),
                "{locale}: 有序列表"
            );
            assert!(
                has(&|x| matches!(x, MdBlock::List { items, .. }
                    if items.iter().any(|i| i.checked == Some(true)) && items.iter().any(|i| i.checked == Some(false)))),
                "{locale}: 任务列表"
            );

            // 行内能力在图鉴正文里逐项出现。
            let text = welcome_document(locale);
            for (needle, what) in [
                ("**", "粗体"), ("~~", "删除线"), ("==", "高亮"), ("`", "行内代码"),
                ("^2^", "上标"), ("~2~", "下标"), ("e^{i\\pi}", "行内公式"),
                ("[^1]", "脚注引用"), ("[[", "维基链接"), ("](https://", "链接"),
            ] {
                assert!(text.contains(needle), "{locale}: 缺 {what} 示例");
            }
        }
    }

    /// 图鉴里的每个 Mermaid 块必须能被 typeset 的矢量布局器接住（非 fallback 卡片）。
    #[test]
    fn welcome_mermaid_blocks_render_as_vectors() {
        use mp_typeset::{items::ApproxMeasurer, mermaid::layout_mermaid};
        use mt_core::theme::{builtin_theme, ThemeId};
        let theme = builtin_theme(ThemeId::Light).colors.resolve(false);
        for locale in ["zh-CN", "en", "ja"] {
            for b in parse_document(welcome_document(locale), false).blocks {
                if let MdBlock::CodeBlock { code, is_mermaid: true, .. } = &b {
                    let mut m = ApproxMeasurer;
                    let diag = layout_mermaid(code, 720.0, 14.0, &theme, &mut m);
                    assert!(diag.supported, "{locale}: Mermaid 落到 fallback:\n{code}");
                }
            }
        }
    }
}
