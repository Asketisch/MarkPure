# MarkPure 完整功能清单

> 本文档详细列出 MarkPure 已实现的全部功能。简要概览与快速开始见 [README.md](../README.md)。
>
> 各功能条目格式：**一句话描述** / **触发方式** / **关键文件路径** / **已知限制**。
>
> 标记说明：✅ 完整可用 · ⚠️ 部分实现（详见条目内说明）。
>
> 注：本清单按当前**纯 Rust GPUI** 实现维护；每个文件 ≤ 500 行，测试优先写在 seam 接口上（契约见根 [AGENTS.md](../AGENTS.md) 与 [GLOSSARY.md](../GLOSSARY.md)）。

---

## 1. 编辑体验

### 1.1 拆分视图（Split View）✅

四种模式状态机：源码 / WYSIWYG / 拆分 / 预览；拆分时两侧共享同一 `TabSession`，滚动与选区保持同步；可拖拽调整分栏比例；视图模式持久化到标签状态。

- **关键文件**：`crates/markpure/src/editor_pane.rs`（`ViewMode` 分发与 `dragging_divider`）、`crates/mp_editor/src/session.rs`
- **触发方式**：命令面板 `view.toggle_source_mode` 循环切换，或视图菜单切换模式

### 1.2 Zen / 全屏专注模式 ✅

`zen_mode` 开关隐藏菜单栏 / 标签栏 / 状态栏 / 左右侧栏（布局让位计算在 `app_window.rs`）；可选光标段落高亮、打字机居中滚动。

- **关键文件**：`crates/markpure/src/state_types.rs`（`zen_mode` 状态）、`crates/markpure/src/app_window.rs`（布局让位）
- **触发方式**：`F11`，macOS 为 `Cmd+Ctrl+F`（macOS 裸 F11 被系统全屏占用，见 `crates/mt_core/src/keymap.rs` 的 `ZEN_MODE_ACCELERATOR`）

### 1.3 Slash Command / 快速插入 ✅

`/` 与 `@` 唤起块插入菜单，并存不冲突；候选来自 `mp_editor::QUICK_INSERT_ITEMS`（含标题、代码块、表格、公式、列表、脚注、目录、Mermaid、PlantUML 等）；插入块为纯 Markdown 文本模板，选中文字与光标落点由模板定义。

- **关键文件**：`crates/mp_editor/src/autocomplete.rs`（`QUICK_INSERT_ITEMS` / `apply_quick_insert`）、`crates/mp_editor/src/block_ops.rs`（`insert_block_template`）、`crates/markpure/src/ime_and_popups.rs`（弹层渲染）
- **触发方式**：行首 / 空行 / 文档开头输入 `/` 或 `@` 弹出候选菜单

### 1.4 块级移动 ✅

`block.move_up` / `block.move_down` 命令（默认 `Alt+↑` / `Alt+↓`）重排当前块；拖入文件 / 图片由 `editor_pane.rs` 的 `on_drop::<ExternalPaths>` 处理（图片自动摄取进 `.assets/images/` 并插入引用）。

- **关键文件**：`crates/mp_editor/src/commands.rs`（`BlockMoveUp` / `BlockMoveDown`）、`crates/markpure/src/editor_pane.rs:423`
- **触发方式**：快捷键 `Alt+↑/↓` 或命令面板

### 1.5 图片调整 / 对齐 ✅

图片点击选中后工具栏提供宽度预设 / 对齐 / alt 文本 / 删除；宽度持久化到 Markdown 扩展语法 `![alt](url){width=300 align=center}`，解析在 `markdown::ast::inline` 的 `parse_image_attrs`。

- **关键文件**：`crates/markdown/src/ast/inline.rs:60`、`crates/markpure/src/wysiwyg_hits.rs`（`HitKind::Image`）、`crates/markpure/src/toolbar.rs`

### 1.6 路径 / 文件自动补全 ✅

快速切换器 `Cmd+P` 模糊匹配工作区文件（候选截断与回绕共用 `PickerNav`）；Wiki 链接 `[[` 触发补全，候选来自工作区文件索引 + 模糊匹配。

- **关键文件**：`crates/markpure/src/picker.rs`（`PickerNav`）、`crates/mp_editor/src/autocomplete.rs`（`wikilink_candidates` / `complete_wikilink`）
- **触发方式**：`Cmd+P`（文件）/ `[[`（Wiki 链接）

### 1.7 上标 / 下标 ✅

`^...^` / `~...~` 词内形式由 `markdown::ast` 跨 Text 事件摘除定界符后合成（pulldown 的定界符 run 不认词内形式）；排版层在 `mp_typeset::inline` 以抬升/降低字形呈现。

- **关键文件**：`crates/markdown/src/ast/parse/mod.rs`（`push_mapped_tail`）、`crates/markdown/src/ast/inline.rs`（`parses_intraword_superscript_and_subscript` 测试）

### 1.8 内联脚注 ✅

pulldown `Event::FootnoteReference` 生成行内热区（`HitKind::FootnoteRef`），点击经 `wysiwyg_hits::scroll_to_footnote` 跳转定义；定义块不入排版文档流，按脚注区独立处理。

- **关键文件**：`crates/markdown/src/footnote.rs`、`crates/mp_typeset/src/inline.rs:333`、`crates/markpure/src/wysiwyg_hits.rs`
- **触发方式**：命令面板 `insert.footnote_ref` / quick-insert「Footnote Reference」项

### 1.9 多光标编辑（Multi-Cursor）✅

多光标与选区统一建模为 `SelectionRange` 列表（主光标在首位），无独立文档模型；输入 / Backspace / Delete / 粘贴编辑统一 fan-out（从后往前避免位置漂移）。边界处理：表格 cell / 代码块 / 只读视图 / IME 组合中 / 同一位置重复 / `MAX_CURSORS` 上限全部覆盖。

- **关键文件**：`crates/mp_editor/src/multi_cursor.rs`、`crates/mt_core/src/selection/`（`SelectionRange` / `MAX_CURSORS`）、`crates/markpure/src/caret_nav.rs`（多光标下的视觉行移动）
- **触发方式**：
  - `Alt + 点击` 添加次光标
  - `Alt + Shift + 点击` 添加 range 次光标
  - `Cmd/Ctrl + D` 选下个匹配并加入多光标
  - `Cmd/Ctrl + Shift + L` 全选所有匹配加入多光标
  - `Cmd/Ctrl + U` 撤销最后一次光标添加
  - `Esc` 清空所有次光标（保留主光标）
- **状态栏**：右下角显示多光标计数（`status.multi_cursor` i18n key，三语均有）

### 1.10 列选择（Column Selection，Alt+Drag）✅

`Alt+拖拽` 拖出矩形，画布按行采样每行左右端点得到 `ColumnLineSample` 列表，经 `flatten_column_samples` 展开为 N 个 range cursor；后续输入 / 删除 / 粘贴全部复用多光标链路，零新增提交路径。表格单元格 / 代码块行自动跳过（`apply_column_selection` 与 `is_atomic` 判定）。

- **关键文件**：
  - `crates/mt_core/src/selection/`（`ColumnLineSample` / `flatten_column_samples`）
  - `crates/mp_editor/src/multi_cursor.rs`（`apply_column_selection`）
  - `crates/markpure/src/editor_pane.rs`（拖拽采样）
- **触发方式**：
  - `Alt + 拖拽` 创建矩形列选（主入口）
  - 命令面板 `edit.add_column_selection`（命令版入口）
  - `Esc` 中途取消拖动
- **状态栏**：拖动中显示列选指示（`status.column_select` i18n key，三语均有）

### 1.11 Vim 模式（Cmd+. 切换）✅

自研 `mp_vim` 状态机（6 模式：normal/insert/visual/visual-line/visual-block/replace），含完整 motions + operators + text objects + counts + 4 个 ex 命令；`V`/`Ctrl-V` 复用 1.10 列选择链路。`visual-line`/`visual-block` 与原生多光标共存，状态变更同步到 `TabSession` 选区。

- **关键文件**：`crates/mp_vim/src/`（`lib.rs` 状态机、`motions.rs` / `objects.rs` / `operators.rs` / `parser/`）、`crates/markpure/src/app_window.rs`（键盘分发先问 Vim）、`crates/mp_vim/tests/properties.rs`（任意键序列模式封闭）
- **触发**：`Cmd+.` 切换启用状态，持久化到 `AppConfig.vim_mode`。
- **motions**：`h j k l` `w b e` `W B E` `0 $ ^` `gg G` `f F t T {char}` `{ } ( )` `%` `H M L`（约 18 个）。
- **operators**：`d c y` + linewise `dd cc yy` + `x` `r{char}` `J` `>>` `<<`。
- **text objects**：`iw aw is as ip ap` `i" a" i' a' i\` a\`` `i( a( i{ a{ i[ a[ i< a<`。
- **ex commands**：`:w`（保存）、`:q`（关闭，脏时拒绝）、`:wq`/`:x`（保存+关闭）、`:e`（从盘重载）。
- **状态栏**：mode 芯片（NORMAL/INSERT/VISUAL/V-LINE/V-BLOCK/REPLACE）+ 暂存区显示 count/operator（`3d`、`ci`、`wq`）。
- **边界**：IME 合成期间 pass-through；只读文档 pass-through；数字上限 999。
- **i18n key**（3 语言 × 6 词）：`status.vim_normal/insert/visual/visual_line/visual_block/replace` + `status.ex_w_saved/q_refused_dirty/e_reloaded` + `cmd.view.toggle_vim_mode` + `dialog.ex_command`。
- **V1 未实现**（V2 候选）：可重映射 keymap、marks、registers、search/replace、window splits、folding、macros、cheat sheet 面板。

---

## 2. 文档与工作区

### 2.1 文件外部变更重新加载提示 ✅

`fs::watcher` 的 OS 事件经 `decide_change` 判定受影响根/文档后，桌面壳 `workspace_transitions::apply(ExternalChange)` 统一处理：未修改的页签直接重载，脏页签弹对话框询问 **重新加载** / **保留我的修改**（含差异预览入口）。

- **关键文件**：`crates/fs/src/watcher.rs`（`decide_change`）、`crates/markpure/src/workspace_transitions/`、`crates/markpure/src/state.rs`
- **参考**：主流编辑器对磁盘文件变化的提示

### 2.2 文件树自动刷新 ✅

`WorkspaceHub::sync_roots` / `refresh_root` 重新遍历当前各根（深度 6），外部变更事件到达时经 2.1 的同一转移入口刷新；当前页签路径过滤避免误关标签。

- **关键文件**：`crates/mp_editor/src/workspace.rs`（`sync_roots` / `refresh_root` / `walk_directory`）、`crates/markpure/src/panels_left.rs`

### 2.3 反链面板 ✅

检查器「Backlinks」页签实时聚合所有链接到当前文档的位置：`WorkspaceHub::find_backlinks` 扫描各根文档的 wikilink 索引，按当前页路径动态计算，无缓存过期问题。

- **关键文件**：`crates/markpure/src/panels_right.rs`（`render_backlinks_tab`）、`crates/mp_editor/src/workspace.rs:125`（`find_backlinks`）、`crates/markdown/src/lib.rs`（`extract_wikilinks`）
- **触发方式**：右侧检查器切换到 Backlinks 页签

### 2.4 标签树 / 标签侧边栏 ✅

检查器「Tags」页签聚合所有 `#tag`（含搜索过滤）；后端遍历 workspace + `extract_tags` 聚合；点击标签 → 过滤 workspace search。索引随文件集变化在 `sync_roots` 时重建（`rebuild_tag_index`）。

- **关键文件**：`crates/markpure/src/panels_right.rs`、`crates/mp_editor/src/workspace.rs:111`（`rebuild_tag_index`）
- **标签嵌套**：用 `/` 分层（如 `#project/foo`）

### 2.5 TOC / 大纲侧边栏 ✅

检查器「Outline」页签从文档模型直接提取标题（可按层级深度与关键词过滤）；点击标题跳转对应字节位置并滚动；命令面板 `insert.toc` 在当前位置插入 `[TOC]` 占位块。

- **关键文件**：`crates/markpure/src/panels_right.rs`（`render_outline_tab`）、`crates/markdown/src/parser.rs`（`extract_headings`）
- **命令**：命令面板 `insert.toc`

### 2.6「复制为 Markdown / HTML / 纯文本」✅

`copy_as_markdown` / `copy_as_html` / `copy_as_plain` 从当前选区生成三种格式写入系统剪贴板（`commands_exec` 落盘剪贴板）；HTML 由 `markdown::to_html_with_diagrams_and_footnotes` 生成。

- **关键文件**：`crates/mp_editor/src/multi_cursor.rs:83`、`crates/markpure/src/commands_exec.rs`
- **触发方式**：Edit 菜单和右键菜单均可触发

### 2.7 Per-workspace CSS ⚠️ 部分实现（变量覆写）

工作区内 `.markpure/theme.json` 与 `.markpure/styles/*.css` 在工作区同步时加载：CSS 里只提取 `--变量: 值;` 覆写 `ThemeColors`（选择器规则被忽略并返回警告），优先级 **workspace > user > builtin**；旧版选择器式样式表不再生效。

- **关键文件**：`crates/mt_core/src/theme/resolve.rs:257`（`apply_workspace_css_vars`）、`crates/mp_editor/src/workspace.rs:270`
- **触发方式**：随工作区打开自动加载；改后重新同步工作区生效

### 2.8 多根工作区（Multi-root Workspace）✅

配置 `workspace_roots: Vec<WorkspaceRoot>` 支持多个根目录；工作区切换 pill 显示在文件树顶部；跨根搜索 / 书签 / 标签页持久化按根绑定（`workspace_root_id`）；所有改变工作区形状的操作统一走 `workspace_transitions::apply`。

- **关键文件**：`crates/mt_core/src/workspace_root.rs`、`crates/markpure/src/workspace_transitions/`、`crates/markpure/src/panels_left.rs`
- **命令**：命令面板 `file.set_active_workspace_root`

### 2.9 文件树深度 ✅

文件树遍历深度为 6（`sync_roots(roots, 6, ...)`，`0` 表示不限）；更深目录可用快速切换器直接打开。搜索的 `max_depth` 独立为 10。

- **关键文件**：`crates/markpure/src/state.rs:155`、`crates/markpure/src/panels_left.rs:242`、`crates/fs/src/walk.rs`（`walk_directory`）

---

## 3. 导出与分享

### 3.1 PDF 真实布局 ✅

`export::blocks` 一次把 Markdown 分类为块（标题/段落/表格/脚注/图片/mermaid），`pdf::document` 用 printpdf 真实行文排版（分页、页眉页脚/页码、图片内嵌）；字体经 `fonts.rs` 选取并子集化嵌入（CJK 字体需通过码位稳定性检查）；表格对齐 / 转义竖线语义在 blocks 层统一处理。

- **关键文件**：`crates/export/src/blocks.rs`、`crates/export/src/pdf/document.rs`、`crates/export/src/pdf/fonts.rs`
- **macOS 字体**：系统字体回退链（DejaVu / Liberation / Noto CJK），缺失时中文为空白而非报错

### 3.2 PNG 图片导出 ✅

自研栅格化管线：`export::raster` 用 cosmic-text 度量 + tiny-skia 光栅化逐行绘制（等宽文本用具名等宽字体，避免泛型回退的无穷步进），图片经 `image` crate 解码内嵌；全程无 DOM、无浏览器运行时。

- **关键文件**：`crates/export/src/raster.rs`、`crates/export/src/png.rs`、`crates/export/src/render.rs`（mermaid 栅格化）
- **触发方式**：File ▸ Export ▸ PNG
- **已知限制**：超长图单张输出；暂未做按章节切多张 PNG

### 3.3 PlantUML 代码块插入 ⚠️ 部分实现

Quick-insert 提供 PlantUML 项，插入 ` ```plantuml ` fenced code block 并保存为 Markdown；`mp_typeset` 不渲染 PlantUML（仅代码高亮显示），与 Mermaid（矢量即时渲染）不同。

- **当前状态**：代码块可插入并保存，但编辑器内只显示为带 `plantuml` 语言标签的代码
- **后续工作**：参考 Mermaid 的 `mp_typeset` 渲染路径实现 PlantUML 渲染
- **关键文件**：`crates/mp_editor/src/block_ops.rs:35`、`crates/mp_editor/src/autocomplete.rs`

---

## 4. 性能与稳定性

### 4.1 Auto-save 计时器 ✅

后台轮询（600ms tick）检查 `AppConfig.editor.auto_save_interval`（0/15/30 秒，设置面板可选）：条件为当前页签已绑定路径且脏；到时直接 `save_active_tab` 落盘，状态栏短暂提示 saving。路径为空的未命名页签不自动保存。

- **关键文件**：`crates/markpure/src/app_window.rs:40`（`start_background_loop`）、`crates/markpure/src/settings_modal.rs:185`（间隔选项）
- **触发条件**：编辑停顿时 + 页签已绑定路径 + 到达设定间隔

### 4.2 大文档排版与可见区绘制 ✅

画布按可见区绘制：`wysiwyg_canvas` 用 `laid.visible_range(scroll_y-120, scroll_y+view_h+120)` 只画视口附近的块，离屏块由 `shed_offscreen` 释放；块级布局经 `layout_cache` 按内容哈希缓存（不变的块跨帧复用，命中后 `LaidBlock::relocate` 重定基到当前文档位置）；超上限时 LRU 摊还淘汰而非整批失效。

- **关键文件**：`crates/markpure/src/wysiwyg_canvas.rs:76`、`crates/mp_typeset/src/layout_cache.rs`（`MAX_ENTRIES = 8192`）、`crates/mp_typeset/src/items.rs`（`LaidBlock::relocate`）
- **已知限制**：1MB+ markdown 解析可能慢（pulldown-cmark 固有开销，与排版无关）

---

## 5. 拼写检查

### 5.1 CJK 支持（平台差异）✅

macOS 通过 `objc2-app-kit::NSSpellChecker` 调用系统拼写检查（`zh-CN` / `ja` / `en` 均走原生 adapter，语言路由在 `spellcheck::select_adapter`）；Windows / Linux 仅英文（内置词典 fallback）。CJK 文本先分词再逐词检查，UTF-16↔UTF-8 偏移在 seam 内重定基。

- **关键文件**：`crates/spellcheck/src/lib.rs`（语言路由 seam）、`crates/spellcheck/src/macos.rs`、`crates/spellcheck/src/english.rs`、`crates/markpure/src/state.rs`（防抖刷新与右键候选菜单）
- **配置**：`AppConfig.spellcheck_enabled`（macOS 默认开启）+ `AppConfig.spellcheck_language`
- **已知限制**：「Add to Dictionary」菜单项暂未持久化；超大文档跳过检查；Windows / Linux 仅英文

---

## 6. 自定义与扩展

### 6.1 自定义片段 / 模板（Snippets / Templates）✅

存储位置 `<config_dir>/snippets/*.md`；`mp_editor::load_snippets` 读取并缓存（为空时提供常用默认模板）；命令面板 `insert.snippet` 选择器插入；变量支持 `{{date}}` / `{{time}}` / `{{uuid}}`（`expand_snippet_template` 展开）。

- **关键文件**：`crates/mp_editor/src/autocomplete.rs:147`、`crates/mp_editor/src/commands.rs`（`InsertSnippet`）
- **i18n**：`snippet.empty` 三语完整翻译

### 6.2 自定义主题导入 / 导出 ✅

JSON 格式主题存储在 `<config_dir>/themes/`；经 `mt_core::theme` 管理（`import_theme_from_path` / `export_theme_to_path` / `delete_custom_theme`）；7 个内置主题（Cadmium Light、Dark、One Dark、Graphite、Ulysses、Material Dark、Blue Topaz）之外可任意添加，设置面板有导入入口。

- **关键文件**：`crates/mt_core/src/theme/mod.rs:231`（`themes_dir`）、`crates/mt_core/src/theme/presets.rs`（内置主题）、`crates/markpure/src/theme_bridge.rs`（`import_custom_theme`）
- **安全**：`validate_theme_id()` 校验 ID；`delete_custom_theme()` 用 `canonicalize` 防止越界

---

## 6.3 工作区搜索替换 ✅

搜索面板（`Cmd+Shift+F`）的替换模式：预览（逐行 before/after 对照，不写盘）→ 确认（两段式，防「预览 A 替换 B」）→ 执行（直接落盘）→ 自动刷新搜索结果。搜索、预览、替换三入口共用 `search::selection` 文件选择 seam（编码探测、二进制判定、扩展名策略），保证看到同一文件集合；替换保留行尾与编码语义（`fs` codec）。

- **关键文件**：`crates/search/src/selection.rs`、`crates/search/src/replace.rs`、`crates/markpure/src/panels_right_extra.rs`（搜索/替换面板）
- **安全护栏**：两段确认；预览截断渲染；替换由文件监视器联动（打开中的非脏标签自动重载，脏标签弹「重新加载/保留」）

## 6.4 标签页会话恢复 ✅

重启后自动恢复上次退出时打开的标签页（README 承诺补齐）。`TabSession` 集合 / 活动页签变化时经 `save_tabs` 落盘（含 `workspace_root_id` 绑定）；启动时会话恢复按路径逐个重开（失效路径静默跳过）→ 恢复活动标签。

- **关键文件**：`crates/mp_editor/src/session.rs:453`（`save_session`）、`crates/mt_core/src/tab.rs`（`save_tabs`）、`crates/markpure/src/state.rs`（启动恢复）

## 7. 已知限制

| 限制 | 说明 |
|------|------|
| PDF 字体依赖系统字体 | 缺 DejaVu/Liberation（拉丁）或 Noto CJK（中文）时对应文字空白，不报错 |
| PlantUML 不即时渲染 | 仅支持 fenced code block 插入（见 3.3） |
| 拼写检查 CJK 仅 macOS | Windows / Linux 只支持英文，UI 通过 Settings tooltip 透明化 |
| 超大文档跳过拼写检查 | 避免拖慢主线程 |
| 1MB+ markdown 解析可能慢 | pulldown-cmark 固有开销，与排版缓存无关 |
| 文件树深度 | 6 层（搜索深度 10）；更深目录用快速切换器打开 |
| Add to Dictionary 未持久化 | 仅显示候选菜单项，无后端个人词典 |
| 工作区 CSS 仅变量覆写 | 选择器规则被忽略（见 2.7） |

---

## 附录：实现时间线

> 旧浏览器栈时代的条目已按纯 Rust 实现重写对应关系；编号沿用历史编号以便追溯。

| 日期 | 编号 | 功能 |
|------|------|------|
| 2026-06-08 | P0-1 | 拆分视图 |
| 2026-06-08 | P0-2 | Zen 专注模式 |
| 2026-06-08 | P0-4 | 文件外部变更重新加载提示 |
| 2026-06-08 | P0-5 | 文件树自动刷新 |
| 2026-06-08 | P0-6 | 反链面板 |
| 2026-06-08 | P0-7 | 标签树 |
| 2026-06-08 | P0-9 | PDF 真实布局 |
| 2026-06-08 | P1-1 | Slash Command |
| 2026-06-08 | P1-2 | 块级移动 |
| 2026-06-08 | P1-3 | 图片工具栏 |
| 2026-06-08 | P1-4 | 路径补全 |
| 2026-06-08 | P1-5 | TOC / 大纲侧边栏 |
| 2026-06-08 | P1-6 | 复制为 Markdown / HTML / 纯文本 |
| 2026-06-08 | P1-7 | Per-workspace CSS（变量覆写） |
| 2026-06-08 | P1-8 | PNG 导出 |
| 2026-06-08 | P1-9 | Auto-save 计时器 |
| 2026-06-08 | P1-10 | 文件树深度调整 |
| 2026-06-08 | P2-1 | 上标 / 下标 |
| 2026-06-08 | P2-2 | 内联脚注 |
| 2026-06-08 | P2-5 | Snippets |
| 2026-06-08 | P2-8 | PlantUML（仅 fenced block） |
| 2026-06-10 | P1-11 | 拼写检查 CJK 支持 |
| 2026-06-13 | P2-6 | 大文档可见区绘制 + 布局缓存 |
| 实际合并 | P2-4 | 多根工作区 |
| 2026-06-14 | P0-3 | 多光标编辑 |
| 2026-06-15 | P2-3 | 列选择（Alt+Drag） |
| 2026-06-16 | P0-8 | 分支式撤销树 |
| 2026-06-17 | P2-7 | Vim 模式（Cmd+. 切换） |
| 2026-09 | — | 工作区搜索替换、标签页会话恢复 |
| 2026-12 | — | 纯 Rust GPUI 重写完成：文档全量切换到 GPUI 实现；E2E 64 场景与属性/差分测试网建立 |

---

**维护说明**：本文档与代码状态同步维护。如发现某条目与实际行为不符，请直接编辑本文件并在 PR 描述中说明。
