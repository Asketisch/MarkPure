# MarkPure

<div align="center">

[![CI](https://github.com/Asketisch/MarkPure/actions/workflows/ci.yml/badge.svg)](https://github.com/Asketisch/MarkPure/actions/workflows/ci.yml)
[![Release](https://github.com/Asketisch/MarkPure/actions/workflows/release.yml/badge.svg)](https://github.com/Asketisch/MarkPure/actions/workflows/release.yml)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/backend-pure%20Rust-orange.svg)](https://www.rust-lang.org/)

English | [简体中文](./README.md)

</div>

<p align="center">
  <b>A WYSIWYG Markdown editor whose files stay plain Markdown.</b><br>
  <sub>Pure Rust + GPUI native rendering · Built-in Vim mode and multi-cursor · Single portable binary</sub>
</p>

## Overview

MarkPure is a fully local, account-free, plugin-free Markdown editor: it looks WYSIWYG while you write, but always saves as standard plain-text `.md`. A folder is your workspace — open it and start writing. The current version is a **pure Rust** application: no frontend, no WebView, no Node toolchain — the entire UI is drawn by GPUI in Rust.

## Features

- **Editing**: WYSIWYG / source dual view (splittable), multi-cursor, column selection, in-house Vim mode, branching undo tree, inline and block math, Mermaid diagrams, wiki links and backlinks
- **Workspace**: file tree, full-text search & replace, tag panel, outline, multi-root workspaces, file watching, auto-save, tab session restore
- **Export**: HTML / PDF / Word / PNG
- **CJK**: CJK-aware word count, multi-encoding auto-detection (GBK / SJIS / Big5, ...), system-level spell check, PDF export with embedded CJK fonts

See [docs/FEATURE-GUIDE.md](./docs/FEATURE-GUIDE.md) for detailed feature descriptions, [docs/FEATURES.md](./docs/FEATURES.md) for per-feature implementation details, and [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) for architecture and build instructions.

## Highlights

- **Lossless pure Markdown**: WYSIWYG both ways — what you see is exactly what is in the file; encoding and line endings are preserved, and a lossy write-back is refused instead of silently corrupting the file
- **Pure Rust native rendering**: GPUI + the `mp_typeset` layout engine draw math, Mermaid and syntax highlighting directly — no bundled browser runtime, a single binary you unzip and run
- **Hand-written Vim mode**: a full state machine (6 modes / 18 motions / 3 operator families / 10+ text objects), not a keymap table
- **Shared multi-cursor & column engine**: an `Alt+drag` rectangle expands straight into multi-cursors; tables and code blocks are skipped
- **Undo is a tree**: stepping back and editing again grows a branch instead of overwriting history
- **Fully local**: notes never leave your machine; the only network access is the image uploader you configure yourself

## Quick start

Requires the Rust toolchain (the workspace uses Rust 2024 edition):

```bash
cargo run                      # launch the app (no frontend dev server needed)
cargo check --workspace        # compile check
cargo test --workspace         # full unit test suite
./scripts/build.sh release     # release build to target/release/markpure
```

Building GPUI on Linux needs system development packages (`libxkbcommon` / `libwayland` / `libfontconfig`, ...); see [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

## Download

Grab the portable build for your platform from [Releases](https://github.com/Asketisch/MarkPure/releases) — unzip and run (macOS ships as an `.app` bundle, other platforms as portable directories). For build and development instructions, see [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

## License

[Apache-2.0](./LICENSE)
