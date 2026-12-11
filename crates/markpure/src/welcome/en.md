---
title: Welcome to MarkPure
edition: pureRust
tags: [welcome, gallery]
---

# Welcome to MarkPure

A local-first WYSIWYG Markdown editor rendered in pure Rust + GPUI: what you write is typeset live, and what you save is always standard `.md`. This document is the feature gallery — every rendering capability, shown inline:
**bold**, *italic*, ***bold italic***, ~~strikethrough~~, ==highlight reveal==, `inline code`, superscript x^2^, subscript H~2~O, inline math $e^{i\pi}+1=0$, a footnote reference[^1], [external link](https://github.com/Asketisch/MarkPure), [[wiki link]] and a hashtag #welcome.

[TOC]

## Lists & Tasks

- Unordered list
  - Arbitrary nesting
    1. Nested ordered list

1. Ordered lists auto-number
2. Task list items below

- [x] Done task (checkbox is clickable)
- [ ] Open task

## Heading Levels

### Level 3
#### Level 4
##### Level 5
###### Level 6

## Blockquotes & Callouts

> A plain quote, nestable:
>
> > A deeper quote.

> [!NOTE]
> Files stay plain-text Markdown on save — no private format.

> [!TIP]
> Type `/` or `@` for quick insert, `[[` for workspace wiki completion, `⌘⇧P` for the command palette.

> [!IMPORTANT]
> The whole UI is GPU-drawn by GPUI directly: no WebView, no Node toolchain.

> [!WARNING]
> External edits that conflict with the buffer trigger a conflict prompt.

> [!CAUTION]
> Destructive actions always ask for confirmation.

## Tables

| Crate | Responsibility | Status |
| :--- | :--- | :---: |
| `mp_typeset` | Block, inline, math & vector layout | ✅ |
| `mp_editor` | Multi-tab sessions, workspace & commands | ✅ |
| `mt_core` | 7 themes and i18n | ✅ |

## Code Blocks

```rust
fn main() {
    let doc = Document::from_content("# Hello MarkPure", None, Encoding::Utf8);
    println!("{} bytes", doc.content().len());
}
```

## Math (pure-Rust TeX typesetting)

Inline: $E = mc^2$ and $x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$.

$$
\lim_{n \to \infty} \left(1 + \frac{1}{n}\right)^n = e
\qquad
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
\qquad
\int_0^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

$$
A = \begin{pmatrix} a & b \\ c & d \end{pmatrix}
\qquad
\binom{n}{k} = \frac{n!}{k!\,(n-k)!}
\qquad
f(x) = \begin{cases} 1, & x \ge 0 \\ 0, & \text{else} \end{cases}
$$

$$
\hat{f} \quad \vec{v} \quad \overline{A} \quad \dot{x} \quad \mathbb{R}^n \quad \mathcal{L} \quad \alpha\beta\gamma\delta \quad \forall \epsilon > 0 \quad \exists \delta \le \epsilon
$$

## Mermaid (live pure-Rust vector rendering)

### Flowchart

```mermaid
flowchart LR
  A[Input] --> B{Parse}
  B -->|AST| C(Typesetter)
  B -->|error| D[Fallback]
  C ==> E((GPU))
  C -.-> F[Frame cache]
```

### Sequence

```mermaid
sequenceDiagram
  participant U as User
  participant E as Editor
  participant T as Typesetter
  U->>E: keystroke
  E->>T: layout request
  T-->>E: DisplayList
  E-->>U: 60fps repaint
  Note over U,T: end-to-end pure Rust
```

### Class

```mermaid
classDiagram
  class Document {
    +Rope text
    +save()
  }
  class TabSession {
    +Selection sel
    +undo()
  }
  Document --> TabSession
```

### ER

```mermaid
erDiagram
  USER ||--o{ DOCUMENT : owns
  DOCUMENT }o--|| TAG : marks
```

### Gantt

```mermaid
gantt
  title Release roadmap
  Kernel rewrite: done, 4d
  Typesetter: 5d
  Packaging: 2d
```

### Pie

```mermaid
pie
  title Crate share
  "mp_typeset": 45
  "mp_editor": 35
  "rest": 20
```

### Mindmap

```mermaid
mindmap
  MarkPure
    Writing
      WYSIWYG
      Vim mode
    Typesetting
      TeX math
      Mermaid vectors
```

### Git graph

```mermaid
gitGraph
  commit
  branch develop
  commit
  commit id: "typeset"
  checkout main
  merge develop
```

---

## More capabilities

- Images: drop a file and it is stored under `.assets/images/` and shown inline; local and remote URLs work, with `![alt](url){width=320 align=center}` attributes.
- `<details>` folds, PlantUML and frontmatter are all insertable via `/`.
- Editing: multi-cursor and column select, branching undo tree, Vim mode, spell check, workspace search & replace, backlinks and bookmarks.
- Look: 7 built-in themes with light/dark, switchable UI language.

[^1]: Footnotes auto-number at the bottom; click the superscript to jump.
