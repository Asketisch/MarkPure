#!/usr/bin/env bash
# 差分层：以旧实现（f5ebf3f，即 HEAD/main）为 oracle，对语料生成 golden。
#
# MarkPure 的 pureRust 重写尚未提交（工作区大改）；旧 crate 的 `to_html`、
# `export_html`、`extract_headings` 等仍在 HEAD 上。把它们放进独立 worktree，
# 用一个小 dumper 逐个跑语料，产出 `backend/crates/markdown/tests/goldens/*.json`。
# 之后 `cargo test -p markdown --test goldens` 对比当前实现与 golden——
# 差异要么在 APPROVED-DIFFERENCES.md 里（有意变更），要么是回归。
#
# 用法： ./scripts/differential-goldens.sh [--rebuild]

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

ORACLE_COMMIT="${ORACLE_COMMIT:-f5ebf3f}"
WORKTREE="target/oracle-worktree"
GOLDENS_DIR="backend/crates/markdown/tests/goldens"
DUMPER_SRC="scripts/oracle/dumper.rs"
CORPUS_DIR="backend/crates/markdown/tests/corpus"

rebuild=0
[ "${1:-}" = "--rebuild" ] && rebuild=1

# 1. 语料：现有文档 + README，复制成独立文件（不改仓库里受 CI/单测影响的真实文件）。
mkdir -p "$CORPUS_DIR"
cp docs/FEATURE-GUIDE.md docs/FEATURES.md docs/ARCHITECTURE.md README.md README.en.md \
  "$CORPUS_DIR/" 2>/dev/null || true
cat > "$CORPUS_DIR/synthetic.md" << 'EOF'
# 合成语料

中文段落、**加粗**、`code`、$e^{i\pi}+1=0$ 与脚注[^1]。

| 左 | 中 | 右 |
|:---|:---:|---:|
| 甲 | 乙 | 丙 |

- [x] 任务一
- [ ] 任务二

> 引用里的 [[wiki]] 与 #标签/层级

![图片](pic.png){width=300 align=center}

[^1]: 脚注定义内容
EOF

# 2. 建旧的 worktree（若不存在或需重建）。
if [ "$rebuild" = "1" ] || [ ! -d "$WORKTREE" ]; then
  rm -rf "$WORKTREE"
  git worktree add --detach "$WORKTREE" "$ORACLE_COMMIT" >/dev/null
fi

# 3. 把 dumper 放进 worktree（旧 crate 的 path 依赖指向 worktree 内的 crate）。
mkdir -p "$WORKTREE/scripts/oracle"
cp "$DUMPER_SRC" "$WORKTREE/scripts/oracle/dumper.rs"
cat > "$WORKTREE/scripts/oracle/Cargo.toml" << EOF
[package]
name = "oracle_dumper"
version = "0.1.0"
edition = "2021"

[dependencies]
markdown = { path = "../../crates/markdown" }
export = { path = "../../crates/export" }
mt_core = { path = "../../crates/core-lib" }
serde_json = "1"
EOF

# 4. 跑旧 dumper（工作目录是 worktree 的 scripts/oracle）。
(
  cd "$WORKTREE/scripts/oracle"
  cargo run --release -q 2>/dev/null || cargo run -q
) > "target/goldens_raw.json" 2>/dev/null

# 5. 组装成可读 golden 文件。
/usr/bin/python3 - "target/goldens_raw.json" << 'PYEOF'
import json, pathlib, sys
raw = json.load(open(sys.argv[1]))
out = {}
for key, value in raw.items():
    out[key] = value
pathlib.Path("backend/crates/markdown/tests/goldens/goldens.json").write_text(
    json.dumps(out, ensure_ascii=False, indent=2)
)
print(f"✅ {len(out)} golden 条目 → backend/crates/markdown/tests/goldens/goldens.json")
PYEOF

git worktree remove "$WORKTREE" --force 2>/dev/null || true
echo "差分层 golden 生成完成。跑 `cargo test -p markdown --test goldens` 对比。"