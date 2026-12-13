# MarkPure 领域词汇表（GLOSSARY）

> 架构审查（2026-12-10）落地后确立的领域名词与深化模块清单。
> 用词约定：module / interface / implementation / depth / seam / adapter / leverage / locality。

## 领域概念

| 术语 | 定义 |
|---|---|
| **工作区（Workspace）** | 一个文件夹即一个工作区；支持多根（multi-root）。 |
| **文档（Document）** | rope 文本缓冲 + 解析态；全文只由 Rust 侧持有，GPUI 画布只消费排版产物。 |
| **分支式撤销树（Undo Tree）** | 撤销历史是树不是栈；可跳转任意分支、剪枝。 |
| **反链（Backlinks）** | 列出所有链接到当前文档的位置。 |
| **标签面板（Tags）** | 聚合 `#tag`，支持 `/` 分层。 |
| **表格往返（Table round-trip）** | parse → render → parse 后列数与单元格不变的保证；`\|` 转义是 invariant 的一部分。 |
| **文件变更判定（Change decision）** | OS 通知 → 受影响根/文档的翻译；路径规范化与用户拼写成对出现。 |
| **图片摄取（Image ingest）** | 任意来源图片 → 规范化字节 + MIME + 安全文件名。 |
| **行号栏（Gutter）** | 所见即所得画布左侧的行号列。行号一律是**源码行号**（与状态栏 `Ln`、源码模式同源），不是另编的视觉行号；空行与纯语法行在排版里没有自己的行，行号跳号。 |
| **软换行逐行显示（Line soft breaks）** | 编辑视图里段内软换行各占一行（行尾留 `↵` 记号），预览与导出按 CommonMark 折成空格。由 `TypesetOptions::line_soft_breaks` 选择，并参与排版缓存键。 |

## 深化模块（seam 一览）

| 模块 | 位置 | seam 之后是什么 |
|---|---|---|
| **命令注册表（Command registry）** | `crates/markpure/src/command_registry/` | id → 强类型命令 → GPUI 动作 → 加速器 → 菜单标签 → 处理器的单一 join；无头 `interpret` 解释器 + `Effect` 应用端。 |
| **选择器导航（PickerNav）** | `crates/markpure/src/picker.rs` | 命令面板/快速切换器共用的候选数、截断（24）、选中夹取、回绕与激活。 |
| **工作区转移（Workspace transition）** | `crates/markpure/src/workspace_transitions/` | 意图 → 无头计划 → 完整效果（配置、按根展开、hub、标签页、会话、主题覆写）。 |
| **文件选择（File selection）** | `crates/search/src/selection.rs` | 编码探测、二进制判定、扩展名策略、`DirKey` 平台 adapter、带 ReDoS 限制的 regex 编译与唯一 walker。 |
| **拼写检查（Spellcheck seam）** | `crates/spellcheck/src/lib.rs` | 语言路由、CJK 分词、UTF-16→UTF-8 偏移重定基；macOS / English 双 adapter。 |
| **表格结构（TableStructure）** | `crates/markdown/src/table.rs` | parse、serialize 与 `\|` 转义 invariant；`ast/parse.rs` 与 `transform_table` 是它的调用方。 |
| **光标感知解析（Caret parse）** | `crates/markdown/src/ast/caret.rs` | 一套语法选项、一个 builder；reveal 是薄 adapter。 |
| **Markdown → blocks** | `crates/export/src/blocks.rs` | 标题/段落/表格（含对齐）/脚注引用/图片（alt+尺寸）/mermaid 源一次性分类；HTML/Word/PDF 是 adapter。 |
| **PDF 组合（Document composition）** | `crates/export/src/pdf/document.rs` | printpdf 状态、分页策略、字体使用与放置；`pdf/mod.rs` 只暴露 `export_pdf`。 |
| **图渲染（Diagram rendering）** | `crates/export/src/render.rs` | mmdc-or-Rust 决策、测试注入与栅格化；`png.rs` 是保存 adapter。 |
| **脚本分类（Script classification）** | `crates/export/src/script.rs` | 一张字符表同时回答「需要什么字体」与「多宽/可否断行」。 |
| **字节保真（Codec）** | `crates/fs/src/io.rs`（`codec` 模块） | bytes → Document → bytes：BOM、编码标签等价、行尾、拒绝不可编码重写、原子写。 |
| **变更通知（Change notification）** | `crates/fs/src/watcher.rs` | OS 事件 → 受影响根/文档决策；FSEvents 与登记拼写是两个 adapter。 |
| **图片摄取（Image ingest）** | `crates/assets/src/ingest.rs` | 数据 URL 剥离、base64 解码、magic-byte MIME 探测、安全命名；local/data-URI/remote 三 adapter，SSRF 分类可注入测试。 |
| **持久化集合（PersistedStore）** | `crates/bookmark/src/store.rs` | 配置目录解析、原子写、损坏恢复、序列化、锁与 ID/时间戳；内存 adapter 供测试。 |
| **行号归并（Gutter entries）** | `crates/mp_typeset/src/gutter.rs` | 排版块的锚点 → 每个视觉行一个源码行号：续行不编号、同行取最小行号、跨块单调递增。绘制在 desktop `wysiwyg_gutter.rs`，只负责画。 |
| **排版缓存（Layout cache）** | `crates/mp_typeset/src/layout_cache.rs` | `(块哈希, 排版开关, 量化宽度, 主题哈希)` 四元组键、LRU 摊还淘汰（翻倍越过上限才整批一次）、超长文档离屏释放。新增排版开关必须进 `BlockFlags`。 |
| **块重定基（Block relocate）** | `crates/mp_typeset/src/items.rs`（`LaidBlock::relocate`） | 缓存按内容做键，命中条目带着**上一次排版**的源字节 / 起始行号 / 块序号；取出后统一换到这次的位置上（锚点、复选框 / 图片 / 脚注热区平移，折叠 / 表格热区换成新块序号）。调用方拿到的块永远对应当前文档。 |
| **动手前选区（Selection before edit）** | `crates/mt_core/src/undo_tree`（`note_selection_before_edit`） | 一次用户输入开始时记下选区，随快照存进撤销节点；撤销回到那一步之前，光标回到动手前的位置（刚格式化的文字重新选中）。 |
| **代码块编辑（Code editing）** | `crates/mp_editor/src/code_edit.rs` | 代码块里的回车与 Tab 不走 Markdown 续行：回车沿用缩进（开括号后再进一级），Tab 在光标处缩进；围栏行除外。 |
| **插入链接 seam（insert_link）** | `crates/mp_editor/src/links.rs` | 链接 / 图片插入共用一处：选中文字即链接文字 / 替代文字，无选区时给占位并选中；空地址的链接落示例地址、图片不插入。弹窗是薄 adapter。 |
| **文档编辑闸门（Edit gate）** | `crates/markpure/src/command_registry/mod.rs`（`document_edit_allowed`） | 文档编辑动作在文本框聚焦时让位给输入框（拒绝时继续传播）；源码区持焦点时选区先镜像到文档（`sync_selection_from_source`）。 |
| **选区编辑统一入口（edit_selection）** | `crates/markpure/src/toolbar.rs` | 工具栏 / 选区浮动条 / 提示弹窗共用的三步：源码选区镜像 → 记动手前选区 → 改完写回源码区（单栏源码模式）。 |

## 已知历史 bug → 现在的测试

- ⌘P 无限循环（越界下标）→ `picker::tests::the_command_palette_bug_class_stays_fixed`
- ⌘B 双重绑定 / `edit.find_replace` 无匹配 → `command_registry::tests::default_accelerators_are_unique_per_scope` 与 `historical_aliases_resolve_to_single_command`
- 表格竖线未转义导致多列 → `markdown/src/table/tests.rs::escaped_pipe_stays_one_cell_across_parse_render_parse`
- 搜索搜不到中文 / Windows 目录身份 → `search/src/tests.rs`，且 `search_and_replace_select_the_same_file_set` 保证三入口同一文件集
- 拼写检查 CJK「仅 macOS」文档失实 → macOS 上 `zh-CN`/`ja` 真实路由到原生 adapter
- 文件监视对已打开文档失效 → `watcher::tests::prefix_decision_respects_path_boundary`（`/proj` vs `/proj2` 边界）
- 缺失 i18n key 显示原始 id → `mt_core` i18n 三表对称测试 + 86 个桌面端键补齐（`i18n/desktop.rs`）
- 词内 `^x^` / `~x~` 原样显示（pulldown 定界符不认词内形式）→ `markdown/src/ast/parse/mod.rs`（`push_mapped_tail` 跨 Text 事件摘除定界符）+ `ast/inline.rs::parses_intraword_superscript_and_subscript`
- 行内公式后紧跟标点时按 TeX 原文显示（标点粘进公式词）→ `typeset/src/inline_words.rs` 数学词自包含 + `lib.rs::inline_math_followed_by_punctuation_typesets`
- 同段「文字+`$$`公式」块序颠倒 / 幽灵空段落 → `markdown/src/ast/parse/mod.rs` DisplayMath 切分（`flush_any_para`）+ 空段落不入文档 + `display_math_splits_paragraph_in_source_order`
- 代码块点击光标错位一整行（锚点从围栏行起算、每行仅 1 锚）→ `CodeBlock.body_range` 取 Text 事件真实区间 + `code.rs` 逐字符锚点 + `code_block_anchors_map_to_body_chars`
- 脚注引用「点击可跳转」不实现 → `HitKind::FootnoteRef` 行内热区 + desktop `wysiwyg_hits::scroll_to_footnote`
- `#welcome` 标签折行把 `#` 与词拆开 → `inline_words.rs` 同 extra 词素不断行 + `tag_hashtag_stays_with_its_word`
- 数学块 live 源码单行长串溢出、无行锚点 → `blocks.rs` 逐行绘制 + 逐行锚点
- 数学重音（`\hat`/`\vec`/`\dot`）浮在字母上方 → `math/constructs.rs::layout_accent` 用字形顶近似
- 所见即所得里回车后看不到换行（严格 CommonMark 下软换行被折成同一行）→ `typeset/src/lib.rs::soft_breaks_take_their_own_line_when_editing` + `inline_words` 分词不拆记号后的空格 + E2E `editing/line_numbers_follow_enter`
- 所见即所得没有行号 / `editor.line_numbers` 配置无消费者 → `gutter.rs` 行号归并（`each_source_line_gets_its_own_number_when_soft_breaks_are_lines` 等）+ `gutter_width_reserves_space_on_the_left` + 同一 E2E 场景
- 行内公式被逐字符拆词、页面显示成带 `^` 的 TeX 原文（「公式词自包含」修过头）→ `inline_words.rs::inline_math_is_one_word` + `punctuation_after_math_starts_a_new_word`、`lib.rs::inline_math_superscript_is_raised`、E2E `smoke/welcome_gallery` 断言展示文本不含 TeX 源码字符
- PNG 导出遇到中文行内代码 / 代码块时其后文字全被推到无穷远（cosmic-text 泛型等宽族对中文回退字形步进为 `inf`）→ `export/src/raster.rs` 具名等宽字体 + `cjk_in_monospace_text_keeps_coordinates_finite`、`cjk_markdown_exports_a_decodable_png`
- 端到端场景 panic 却报「通过」（只看 `trace.failure`）→ `mp_e2e/src/support/evidence.rs::scenario_panic_is_a_failure`、`panic_payload_message_is_readable`
- 任意字节「读得出来就写得回去」的属性断言对有损解码不成立（随机失败）→ `fs/tests/properties.rs::prop_encoding_roundtrip_stable` 改为「写回成功则格式不变；被拒绝则文件逐字节不变」+ `lossy_big5_decode_is_refused_without_touching_the_file`
- 在上方编辑后下方块的位置全部过期（排版缓存按内容做键，命中条目带旧源字节 / 行号 / 块序号：行号少一行、点击与 ↑↓ 落旧字节、两段内容相同的标题共用折叠热区）→ `LaidBlock::relocate` + `mp_typeset/tests/cache_positions.rs` 3 个测试 + E2E `flows/cache_positions_follow_edits`
- 块数超过缓存上限（8192）的文档掉进「排了又删、删了又排」的淘汰雪崩（1.1 万块空闲帧 258ms）→ LRU 淘汰改摊还（翻倍越过上限才整批一次）+ `layout_cache::tests::oversized_cache_evicts_coldest_entries_only`
- 代码块里的回车续写 Markdown 列表 / 引用标记、不保留缩进 → `mp_editor/src/code_edit.rs`（`enter_inside_a_code_block_does_not_continue_a_list` 等 4 个单测）+ E2E `flows/code_block_typing`
- 「插入链接」弹窗永远插 `[link](url)`、选中文字被整段替换；弹窗里回车无反应；「插入图片」打开的是链接弹窗 → `mp_editor/src/links.rs`（3 个单测）+ 提示类弹窗回车即确定（`modals_prompts.rs`）+ `ModalKind::ImagePrompt` + E2E `flows/link_and_image_prompt`
- 格式化之后 ⌘Z 撤销的是上一次登记快照时的光标（刚格式化的词没有重新选中）→ `undo_tree.note_selection_before_edit` + `mp_editor::undo_returns_the_caret_to_where_the_edit_began` + E2E `chrome/source_pane_drives_formatting`
- 源码模式里 ⌘Z / 工具栏撤销走源码编辑器自己的历史（里面没有工具栏那一步，按了没反应）；工具栏格式化后源码区停在旧文字 → 两侧共用文档撤销树 + `sync_source_editor_from_tab` 整份写回（连选区）+ 同一 E2E 场景
- 提示类弹窗里的快捷键 / 焦点兜底、非活动检查器标签点不到 → `insp-tab-N-hit` 可定位外壳 + E2E `flows/undo_tree_panel`
