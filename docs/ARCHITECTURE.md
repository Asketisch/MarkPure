# MarkPure 架构与开发指南

> 项目简介见 [README.md](../README.md)；功能清单见 [FEATURES.md](./FEATURES.md)。

## 1. 架构

MarkPure 是**纯 Rust GPUI 原生应用**：没有前端、没有 WebView、没有 Node 工具链。全部 UI 用 GPUI 在 Rust 里绘制，文档排版由自研排版引擎完成，保存始终是标准纯文本 `.md`。

```
┌─────────────────────────────────────────────────────────┐
│  markpure 桌面壳（GPUI 窗口、命令分发、面板与画布绘制）     │
│  command_registry join 表 → 无头 interpret → Effect      │
│  wysiwyg_canvas 只画可见区；行号栏 / 命中区 / 工具栏渲染    │
└──────────────────┬──────────────────┬────────────────────┘
                   │ 无头会话           │ 排版产物
┌──────────────────▼───┐  ┌───────────▼──────────────────┐
│ mp_editor             │  │ mp_typeset 排版引擎            │
│ 多标签会话 / 命令目录   │  │ 块·行内·行号归并·公式·Mermaid  │
│ 多光标·撤销·工作区索引   │  │ 布局缓存（键 + 重定基）          │
└──────────┬────────────┘  └───────────┬──────────────────┘
           │ markdown::ast 解析（sourcemap）│
┌──────────▼───────────────────────────▼──────────────────┐
│ mt_core（配置/i18n/主题/keymap/Document/undo_tree）        │
│ markdown · fs · search · spellcheck · assets · bookmark  │
│ export（blocks 一次分类 → HTML/Word/PDF/PNG adapter）     │
└─────────────────────────────────────────────────────────┘
```

数据流四条主线：

- **命令**：键盘/菜单 → `command_registry` join 表（id→命令→动作→加速器→菜单标签→处理器）→ 无头 `interpret` 产出 `Effect` → `commands_exec::execute_app_command` 应用到窗口。命令解释器是纯函数，在 `Window` 之外即可测试。
- **文档**：`TabSession`（rope + selection + undo_tree）→ `markdown::ast` 解析 → `mp_typeset` 排版成 `LaidDocument` → GPUI 画布（`wysiwyg_canvas.rs`）按可见区绘制；命中、滚动与光标移动都基于排版锚点。
- **文件变更**：`fs::watcher` 的 OS 回调 → `decide_change` 判定受影响根/文档 → `workspace_transitions::apply(ExternalChange)` → 重载或冲突提示。
- **导出**：`export::blocks` 一次把 Markdown 分类为块（标题/段落/表格/脚注/图片/mermaid），HTML、Word、PDF adapter 各自渲染，PNG 走自研栅格化（`export::raster`，tiny-skia + cosmic-text），不依赖任何浏览器运行时。

### 技术栈

| 层 | 技术 |
|---|---|
| UI 框架 | GPUI（gpui-kit 0.13，GPU 原生绘制；macOS Metal / Windows DirectX / Linux Vulkan·wgpu） |
| 文本缓冲 | ropey |
| Markdown 解析 | pulldown-cmark 0.13（AST + sourcemap） |
| 排版 | 自研 `mp_typeset`：tiny-skia 光栅化、cosmic-text 度量、syntect 语法高亮、TeX 数学与 Mermaid 矢量排版 |
| 文件监视 / 编码 | notify 8 / chardetng + encoding_rs |
| 拼写检查 | macOS `NSSpellChecker` 桥接（中日英）/ 英文词典 fallback |
| 导出 | printpdf 0.7（字体子集化嵌入）/ docx-rs / tiny-skia + cosmic-text（PNG） |

### 目录结构

13 个 crate 平铺在 `crates/`（目录名 = 包名），依赖方向 `markpure → mp_editor/mt_core → 功能 crate`，功能 crate 之间禁止互相依赖（例外：`mp_editor` 直接消费 `spellcheck`/`search`/`bookmark` 等会话级库）。

```
MarkPure/
├── Cargo.toml                    # workspace 根（Rust 2024 edition）
├── crates/
│   ├── markpure/                 # GPUI 桌面壳：窗口、命令注册表、面板、画布
│   ├── mp_e2e/                   # E2E 测试驱动器（独立二进制，无头驱动真实窗口）
│   ├── mp_editor/                # 无头多标签会话、命令目录、多光标、工作区索引
│   ├── mt_core/                  # 配置、i18n、主题、keymap、Document/selection/undo_tree
│   ├── mp_typeset/               # 排版引擎（块/行内/TeX 数学/Mermaid/行号归并）
│   ├── markdown/                 # AST 解析、sourcemap、表格往返、frontmatter、mermaid 校验
│   ├── export/                   # HTML / PDF / Word / PNG 导出
│   ├── fs/                       # 文件 I/O 编解码、目录遍历、文件变更判定
│   ├── search/                   # 工作区搜索/替换（文件选择 seam）
│   ├── spellcheck/               # 拼写检查（语言路由 seam + macOS/English adapter）
│   ├── assets/                   # 图片摄取与远程上传
│   ├── bookmark/                 # 书签持久化
│   └── mp_vim/                   # 自研 Vim 状态机（纯状态机）
├── scripts/                      # 构建、打包、版本同步、验证脚本
├── docs/                         # 架构、功能、测试文档
├── resources/icons/              # 应用图标
└── distribution/                 # 分发包配置（Info.plist、desktop 文件）
```

深化模块（命令注册表、文件选择、拼写检查路由、表格结构、排版缓存、文件变更判定……）的清单与契约见根目录 [GLOSSARY.md](../GLOSSARY.md) 与 [crates/AGENTS.md](../crates/AGENTS.md)。

## 2. 下载安装

从 [Releases](https://github.com/Asketisch/MarkPure/releases) 下载对应平台的便携包，解压即用，不需要额外的运行时（纯 Rust 原生渲染，无 WebView 依赖）：

| 平台 | 包 | 说明 |
|------|-----|------|
| macOS (Apple Silicon) | `MarkPure-v*-macos-arm64.zip` | 解压后拖入「应用程序」。未做公证，首次打开需右键 → 打开 |
| macOS (Intel) | `MarkPure-v*-macos-x64.zip` | 同上 |
| Windows | `MarkPure-v*-windows-x64.zip` | 解压后进入 `MarkPure-windows/` 目录，双击 `markpure.exe` |
| Linux (x64) | `MarkPure-v*-linux-x64.tar.gz` | 解压后运行包内可执行文件，说明见包内 README |
| Linux (ARM64) | `MarkPure-v*-linux-arm64.tar.gz` | 同上（树莓派 4+/ARM 服务器等） |

每个 Release 附 `SHA256SUMS.txt`，可用于校验下载完整性。

## 3. 构建

### 前置依赖

只需 [Rust 工具链](https://www.rust-lang.org/tools/install)（stable，workspace 使用 2024 edition）。Linux 上编译 GPUI 还需要系统开发包：

```bash
# Debian / Ubuntu
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-dev \
  libwayland-dev libfontconfig1-dev libfreetype6-dev libvulkan-dev pkg-config
# Fedora
sudo dnf install libxkbcommon-devel libxkbcommon-x11-devel libwayland-devel \
  fontconfig-devel freetype-devel libvulkan-devel
```

PDF 导出需要的系统字体（DejaVu / Liberation / Noto CJK 等）也建议一并装齐，缺字体时导出会退化但不报错。

### 开发运行

在**仓库根目录**一条命令启动，无需任何前端 dev server：

```bash
cargo run                      # 直接启动应用
cargo check --workspace        # 快速编译检查
```

### 构建与打包

```bash
# 一键构建（纯 Rust，无前端步骤）
./scripts/build.sh             # debug
./scripts/build.sh release     # release，产物在 target/release/markpure

# 各平台打包
./scripts/bundle-macos.sh      # → target/MarkPure.app（含 ad-hoc 签名）
./scripts/bundle-windows.sh    # → target/MarkPure-windows/
./scripts/bundle-linux.sh      # → target/MarkPure-linux/
```

三个打包脚本都支持 `SKIP_BUILD=1`（跳过构建，直接打包已有二进制）与 `TARGET_DIR=`（指定 cargo target 子目录，交叉编译时用），CI 的发布流程正是这样调用的。其中 `SKIP_BUILD=1` 配合 `TARGET_DIR=` 指向交叉编译产物目录是 CI 的标准用法。

CI 矩阵与各平台产物细节见 [.github/workflows/release.yml](../.github/workflows/release.yml) 文件头注释。脚本的逐项契约见 [scripts/AGENTS.md](../scripts/AGENTS.md)。

## 4. 开发测试

```bash
cargo check --workspace                    # 编译检查
cargo clippy --workspace --all-targets -- -D warnings   # lint（CI 零 warning 门禁）
cargo test --workspace --exclude mp_e2e    # 全量单测（386 个；mp_e2e 单独跑）
cargo run -p mp_e2e -- --list              # 列出端到端场景
cargo run -p mp_e2e                         # 跑全部 64 个 E2E 场景
./scripts/check-file-size.sh               # 文件行数预算（.rs ≤ 500 行）
./scripts/verify.sh quick                  # 一键：体积审计 + 核心单测 + E2E smoke
```

验证体系（E2E、属性测试、差分 golden）的分层、入口与硬性规则见 [TESTING.md](./TESTING.md)。改功能 crate、桌面命令/UI、打包脚本时该跑哪套，按根目录 [AGENTS.md](../AGENTS.md) 的验证矩阵选跑。

CI 在每次 push 到 `main` 与每个 PR 上跑：Linux 全量单测（含体积审计与 clippy 零警告门禁）、E2E 场景（观察模式，当前不阻塞合并）、macOS / Windows 编译检查。

## 5. 发布新版本

```bash
# 1. 同步版本号到 Cargo.toml / Cargo.lock / Info.plist / 关于页（以根 Cargo.toml 为唯一来源）
./scripts/sync-version.sh 0.2.0

# 2. 提交版本变更
git commit -am "chore(release): v0.2.0"

# 3. 打 tag 并推送——CI 自动构建五平台产物并创建 Release
git tag v0.2.0
git push origin main v0.2.0
```

tag 的 `X.Y.Z` 必须与根 `Cargo.toml` 的 `[workspace.package].version` 一致，CI 会校验；产物自检与 `SHA256SUMS.txt` 一并发布。

## 6. 已知限制

- PDF 导出依赖系统字体：拉丁文需 DejaVu / Liberation，中文需文泉驿 / Noto CJK（缺失时 PDF 中文为空白，不报错）
- 拼写检查的中文/日文仅 macOS 可用（Windows / Linux 目前只查英文）
- PlantUML / Draw.io 目前只插入代码块，不做即时渲染
- 发布产物未做代码签名与公证：macOS 首次打开需右键 → 打开，Windows 可能出现 SmartScreen 提示
- 部分主题只有变量覆写实现（工作区 CSS 仅提取 `--变量` 覆写主题色，不支持选择器规则）
