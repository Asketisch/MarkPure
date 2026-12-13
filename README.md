# MarkPure

<div align="center">

[![CI](https://github.com/Asketisch/MarkPure/actions/workflows/ci.yml/badge.svg)](https://github.com/Asketisch/MarkPure/actions/workflows/ci.yml)
[![Release](https://github.com/Asketisch/MarkPure/actions/workflows/release.yml/badge.svg)](https://github.com/Asketisch/MarkPure/actions/workflows/release.yml)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/backend-pure%20Rust-orange.svg)](https://www.rust-lang.org/)

[English](./README.en.md) | 简体中文

</div>

<p align="center">
  <b>所见即所得的 Markdown 编辑器，但文件始终是纯 Markdown。</b><br>
  <sub>纯 Rust + GPUI 原生渲染 · 内置 Vim 模式与多光标 · 单文件便携运行</sub>
</p>

## 简介

MarkPure 是一个纯本地、无账号、无插件的 Markdown 编辑器：写作时所见即所得，保存时始终是标准纯文本 `.md`。
一个文件夹就是一个工作区，开箱即用。当前版本是**纯 Rust 架构**——没有前端、没有 WebView、没有 Node 工具链，全部界面由 GPUI 在 Rust 里直接绘制。

## 功能

- **编辑**：所见即所得 / 源码双视图（可拆分）、多光标、列选择、自研 Vim 模式、分支式撤销树、行内与块级公式、Mermaid 图、Wiki 链接与反链
- **工作区**：文件树、全文搜索与替换、标签面板、大纲、多根工作区、文件监视、自动保存、标签页会话恢复
- **导出**：HTML / PDF / Word / PNG
- **中日文**：CJK 感知的词数统计、多编码自动检测（GBK / SJIS / Big5 等）、系统级拼写检查、PDF 导出嵌入 CJK 字体

详细功能说明见 [docs/FEATURE-GUIDE.md](./docs/FEATURE-GUIDE.md)，逐项实现细节见 [docs/FEATURES.md](./docs/FEATURES.md)，架构与构建见 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 特点

- **纯 Markdown 无损**：所见即所得与纯文本双向无损，存出来就是文件里的内容；编码与换行保真，无法无损写回时拒绝落盘而不是悄悄损坏文件
- **纯 Rust 原生渲染**：GPUI + `mp_typeset` 排版引擎直接绘制公式、Mermaid 与代码高亮，不打包浏览器运行时，单二进制解压即用
- **Vim 模式自研**：完整状态机（6 模式 / 18 motion / 3 类 operator / 10+ text object），不是按键映射表
- **多光标与列选共用引擎**：`Alt+拖拽` 矩形选区直接展开为多光标，表格代码块自动跳过
- **撤销是树**：改错后回到旧状态再改，会长出分支而不是覆盖历史
- **完全本地**：笔记不上云，唯一联网是你主动配置的图片上传器

## 快速开始

需要 Rust 工具链（workspace 使用 Rust 2024 edition）：

```bash
cargo run                      # 直接启动应用（无需前端 dev server）
cargo check --workspace        # 编译检查
cargo test --workspace         # 全量单测
./scripts/build.sh release     # release 构建到 target/release/markpure
```

Linux 下编译 GPUI 需要系统开发包（`libxkbcommon` / `libwayland` / `libfontconfig` 等），见 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 下载

从 [Releases](https://github.com/Asketisch/MarkPure/releases) 下载对应平台的便携包，解压即用（macOS 为 `.app` 包，其余平台为免安装便携目录）。构建与开发说明见 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 许可证

[Apache-2.0](./LICENSE)
