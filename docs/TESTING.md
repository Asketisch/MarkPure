# MarkPure 验证体系

MarkPure 的验证分三层，按 Claude Code 团队验证方法论（E2E 证据优先、属性测试找边界、旧系统当差分 oracle）设计。入口只有一个：

```bash
./scripts/verify.sh                # 全部（单测 + E2E + 属性 + 差分）
./scripts/verify.sh quick          # 体积审计 + 核心单测 + smoke（< 1 分钟）
./scripts/verify.sh e2e [过滤]     # 只跑 E2E
./scripts/verify.sh property       # 只跑属性测试
./scripts/verify.sh diff           # 只跑差分对比（需先生成 golden）
```

## 三层总览

| 层 | 内容 | 放哪 | 命令 |
|---|---|---|---|
| **E2E** | 无头 GPUI 窗口驱动真实应用：真实事件分发、真实像素证据、磁盘字节断言 | `crates/mp_e2e/`（独立 crate `mp_e2e`，避免把 `test-support` 并入单测编译） | `cargo run -p mp_e2e` |
| **属性** | proptest 生成器：往返/幂等/不动点/不变量 | `crates/*/tests/properties*.rs` | `cargo test --workspace prop_` |
| **差分** | 旧实现（`f5ebf3f`）做 oracle，对比 `to_html`/`extract_*` | `crates/markdown/tests/goldens.rs` | `cargo test -p markdown --test goldens` |

## E2E

驱动器在无头 GPUI 上下文（`HeadlessAppContext` + 离屏 Metal/WGPU 渲染）里启动**真实的** `MarkPureWindow`——不 mock、不绕过 UI。

- **输入走真实路径**：普通字符键 → 应用 `EntityInputHandler::replace_text_in_range`（与输入法提交同一条路）；`enter`/`tab`/方向 → keydown → 根元素 `handle_key_down` → Vim 状态机 / live_ops；`accel("cmd.id")` 读**用户实际配置的快捷键**触发。
- **断言只看两类**：磁盘字节（`expect_file*`）+ UI 可观测状态（`expect_ui/expect_text/expect_status/expect_caret/expect_tabs`）。不断言像素坐标、字体、时间戳。
- **证据留痕**：`target/e2e/<场景id>/` 下有 `trace.jsonl`（每步动作 + UI 快照）、`NN-<step>.png`（真实渲染帧；通过只留首尾，失败全留）、`report.md`（第几步、期望 vs 实际、差异 diff）。
- **隔离**：每场景独立子进程 + 独立 `MARKPURE_CONFIG_DIR`（进程级环境变量，散落 9 个文件，故不共享）。
- **定时逻辑**用虚拟时钟 `advance(ms)`；OS 文件监视这类墙钟事件用有上限的 `wait_until`（禁止固定 sleep）。
- **panic 即失败**：场景体里的普通 `assert!` / `unwrap` / 越界同样是失败（`Trace::record_panic`）。通过与否只看 `trace.failure`，所以 panic 必须落到它——曾有一版漏了这一步， panic 的场景带着「通过」退出，好几个场景从未真正跑通。
- **断言对象要对**：`app.text()` 是文档**源码**（源码里本来就有 `x^2^` 这样的定界符）；要看渲染结果就读 `laid_doc` / `parsed` 的展示文本。
- **画布产物是上一帧的**：`last_gutter`、`last_paint_hits`、`laid_doc` 都是绘制时写的，读之前先 `app.pump()` 渲染一帧。
- **定位元素**：控件要先 `.test_support()` 登记，驱动器才能按 id 观测 / 点击；同名 id（侧栏、检查器、源码编辑器的输入框都叫 `input-state`）用 `window.within("作用域")` 限定，无作用域查询遇到重名直接 panic。
- **`accel(id)` 只对有快捷键的命令有效**：读的是用户当前键位。`format.bold` 按设计不绑键（⌘B 归侧栏开关），要走工具栏按钮 `ft-b-hit`。

场景目录（`crates/mp_e2e/src/scenarios/`）按功能组拆分，当前 64 个：

| 组 | 覆盖 |
|---|---|
| `smoke` | 启动渲染、键入→保存→磁盘字节（驱动器自检）、欢迎页渲染回归 |
| `editing` | 行内切换（⌘I + 工具栏）、smart_enter、撤销树、源码⇄WYSIWYG、多光标、行号栏跟随回车 |
| `vim` | motions/operators、三种 visual、ex 命令、中文输入 |
| `file_fidelity` | GBK/SJIS/Big5/CRLF/BOM 保真、lint_on_save、自动保存、外部修改、会话恢复 |
| `workspace` | 文件树、全局搜索替换、标签/反链/大纲 |
| `export` | HTML/PDF/Word/PNG 产物校验 |
| `settings` | 主题、语言、损坏配置恢复、改键后 accel 用新键 |
| `views` | 模式切换、预览只读、分屏同步、禅 / 专注 / 打字机、滚动跟随、大纲点击 |
| `mouse` | 点击定位、拖选、双击选词、Shift 扩展、修饰方向键 |
| `blocks` | 复选框与折叠、表格编辑、`/` 快速插入、双链补全、输入法组字、右键菜单与工具栏 |
| `chrome` | 查找栏、命令面板、快速切换、标签页管理、工作区搜索面板、设置弹窗、文本框快捷键归属、源码模式选区与撤销 |
| `flows` | 插入链接 / 图片、代码块内回车与 Tab、引用与标题回车、缓存位置跟随编辑、撤销历史面板 |
| `probe` | 当前正在诊断的问题的最小复现（问题关闭后就地精简） |

场景契约补充（沿用上文总则）：

- **欢迎页**：启动时有一个内容非空的「Untitled」标签页。流程场景先用 `FileCloseTab` 把它关掉再从空标签栏开始（`close_welcome`）。
- **失败看报告**：`trace.fail` 只记录不中断，失败步骤号与期望 / 实际差异在 `target/e2e/<场景id>/report.md`；子进程 stdout 不落盘，调试打印用 `eprintln!`。
- **`app.read` 没有 `cx`**：读实体状态用 `app.with_raw(|window, cx| entity.read(cx))`（先克隆 `Entity`）。
- **点击走真实命中测试**：会点到覆盖在上面的元素——遮挡缺陷就是靠它暴露的；源码区输入用 `type_in_source`，任意已登记输入框用 `type_into_focused`。

## 属性测试

`proptest`（`cases=256`），失败输入持久化到各 crate 的 `proptest-regressions/` 并入库（回归永久重放）。

| 位置 | 性质 |
|---|---|
| `markdown/tests/properties.rs` | SourceMap `source_of`↔`text_of_source` 互逆（锚点内）；`shift_source` 逐锚点 clamp 复合 |
| `markdown/tests/properties_table.rs` | `render_table(parse_table(t))` 不动点；`FormatAlign` 幂等 |
| `mt_core/tests/properties.rs` | `lint_markdown` 幂等 |
| `mt_core/tests/properties_config.rs` | `migrate_workspace_roots` 幂等；load→save→load 收敛 |
| `mp_vim/tests/properties.rs` | 任意键序列模式封闭、ex 解析不 panic、pending 序列化可打印 |
| `fs/tests/properties.rs` | read→write：写回成功则编码/换行保持；写回被拒绝（有损解码，如 Big5 非法序列）则文件逐字节不变 |
| `mp_typeset/tests/properties.rs` | `byte_to_point`→`point_to_byte` 落回同一排版块 |
| `mp_editor/tests/properties.rs` | undo 到根恢复初始、redo 到最深恢复最终 |

性质边界（已知设计语义，非 bug）：SourceMap 锚点间隙不互逆、typeset 无排版块（水平线/脚注定义）坐标反查非定义域——测试在这些域内跳过而非放宽断言。

## 差分

以**重写前的旧实现** `f5ebf3f` 为 oracle（生成 golden 时用 git worktree 拉出该提交）：

```bash
./scripts/differential-goldens.sh   # 建旧 worktree → 旧 dumper 跑语料 → goldens/goldens.json
cargo test -p markdown --test goldens   # 当前实现 vs golden
```

- 语料：`docs/*.md`、`README*.md` + `corpus/synthetic.md`（由脚本生成，不入库）。
- 对比面：`to_html_with_diagrams_and_footnotes`、`extract_headings/wikilinks/tags`（dumper 与测试双端同构）。
- 有意变更记录在 `goldens/APPROVED-DIFFERENCES.md`（前缀匹配）；未批准的差异即回归，测试失败并打印旧/新输出。
- golden 是生成物，不入库；CI 只跑对比测试，golden 不存在时优雅跳过。

## 按改动范围选跑（verify 技能内也有）

| 改动 | 必跑 |
|---|---|
| `document/edits.rs`、`selection/*` | `prop_`（mp_editor）+ `editing/` 多光标场景 |
| `fs/io.rs` | `file_fidelity/` 全部 |
| `config/*`、`keymap.rs` | `settings/` + `prop_config` |
| `live_ops.rs`、`wysiwyg_canvas.rs`、`wysiwyg_gutter.rs` | `editing/` 全部 |
| `mp_typeset/src/inline*.rs`（分词 / 行内排版） | `smoke/welcome_gallery` + `mp_typeset` 单测 |
| `command_registry/`、`keymap.rs` | `settings/keybinding_override` |
| `markdown/*`、`export/*` | `prop_`（markdown）+ `export/` + 差分 |
| 任何改动 | `verify.sh quick` |

## 待补清单（重写尚未实现，场景暂不入库）

- 源码视图按真实键盘流驱动（当前用 `window.input` 直连 gpui-kit 输入；等源码编辑器聚焦语义稳定后改 `type_text`）。
- PDF 文本抽取断言（`printpdf` CID → ToUnicode 解码；当前只验结构）。旧 `scripts/lib/pdf_extract.py` 可参照移植。
- `workspace.replace` 通过**真实 UI 面板**（当前直接走 `WorkspaceHub` 服务层；等替换面板稳定后加命令流场景）。
- 差分：旧浏览器栈时代的往返 oracle 已随纯 Rust 重写退役，往返回归改由 `markdown` crate 属性测试承担；当前差分仅覆盖 Rust 侧 `to_html*` / `extract_*`。

## 硬性规则

- ❌ 场景里不加 `sleep` / 固定等待（用 `advance` / `wait_until`）。
- ❌ 失败场景不重试、不 `#[ignore]`、不删掉让套件变绿。
- ❌ 不断言像素坐标 / 字体 / 时间戳。
- ❌ 放宽断言必须对应「真实行为变更 + 期望更新」，并在提交说明写明。
- 新增场景：断言只看磁盘字节 + UI 可观测状态；每个文件 ≤ 500 行（`check-file-size.sh`）；clippy 零 warning。