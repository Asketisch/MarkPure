pub mod ast;
pub mod folding;
pub mod footnote;
pub mod frontmatter;
pub mod mermaid;
pub mod parser;
pub mod render;
pub mod reveal;
pub mod sourcemap;
pub mod table;

pub use parser::{parse_markdown, extract_headings, to_html, extract_wikilinks, WikiLink, extract_tags, MarkdownTag};
pub use folding::{FoldRange, compute_folding_ranges, toggle_fold, get_collapsed_display_range, position_in_range, get_parent_fold};
pub use table::{TableStructure, TableOpType, CellAlign, parse_table, render_table, transform_table, validate_table, find_tables};
pub use mermaid::{DiagramType, MermaidError, MermaidResult, MermaidCompletion, validate_mermaid, extract_mermaid_blocks, parse_mermaid, get_mermaid_suggestions, render_mermaid_with_cli, render_mermaid_to_svg_cached, render_mermaid_to_png_cached};
pub use render::{to_html_with_diagrams, to_html_with_diagrams_and_footnotes};
pub use frontmatter::{Frontmatter, FrontmatterFormat, FrontmatterBounds, FrontmatterValue, FrontmatterError, FrontmatterCompletion, CompletionKind, parse_frontmatter, validate_frontmatter, update_frontmatter_field, get_frontmatter_completions, find_frontmatter};
pub use footnote::{Footnote as FootnoteDef, collect_footnotes, render_footnote_section, render_footnote_ref_html, render_footnote_def_li_html};
