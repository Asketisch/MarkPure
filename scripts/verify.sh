#!/usr/bin/env bash
# 验证入口：分层运行 E2E / 属性 / 差分测试。
#
# 用法：
#   ./scripts/verify.sh              # 全部（e2e + property + diff）
#   ./scripts/verify.sh quick        # 体积审计 + 核心单测 + smoke 场景（< 1 分钟目标）
#   ./scripts/verify.sh e2e [过滤]   # 只跑 E2E（过滤串传给 mp_e2e，如 "vim" "file_fidelity"）
#   ./scripts/verify.sh property     # 只跑属性测试
#   ./scripts/verify.sh diff         # 只跑差分（需要 git worktree 生成 oracle）

set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

mode="${1:-all}"
shift || true

fail=0

run() {
  local name="$1"; shift
  echo "━━━ $name ━━━"
  if "$@"; then
    echo "✅ $name"
  else
    echo "❌ $name"
    fail=1
  fi
  echo
}

case "$mode" in
  quick)
    run "文件体积审计" ./scripts/check-file-size.sh
    run "核心单测（排除 e2e 驱动器）" cargo test --workspace --exclude mp_e2e --locked
    run "E2E smoke" cargo run -p mp_e2e --locked -- smoke
    ;;
  e2e)
    run "E2E 场景 ($*) " cargo run -p mp_e2e --locked -- "$@"
    ;;
  property)
    run "属性测试" cargo test --workspace --exclude mp_e2e --locked -- prop_
    ;;
  diff)
    if [ -f backend/crates/markdown/tests/goldens/goldens.json ]; then
      run "差分比较测试" cargo test -p markdown --locked --test goldens
    else
      echo "⚠  尚未生成 golden：先运行 ./scripts/differential-goldens.sh（需要 git worktree + 旧树的 Rust 工具链）"
      echo "   生成后，`cargo test -p markdown --test goldens` 会对比当前实现与旧实现。"
    fi
    ;;
  all)
    run "文件体积审计" ./scripts/check-file-size.sh
    run "全量单测（排除 e2e 驱动器）" cargo test --workspace --exclude mp_e2e --locked
    run "E2E 全部场景" cargo run -p mp_e2e --locked --
    run "属性测试" cargo test --workspace --exclude mp_e2e --locked -- prop_
    run "差分比较测试" cargo test -p markdown --locked --test goldens
    ;;
  *)
    echo "用法: $0 [quick|e2e|property|diff|all] [过滤...]"
    exit 2
    ;;
esac

if [ "$fail" -ne 0 ]; then
  echo "有失败的检查。E2E 证据在 target/e2e/<场景id>/（trace.jsonl、PNG、report.md）。"
  exit 1
fi
echo "全部通过 ✅"
