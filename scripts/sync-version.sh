#!/bin/bash
set -euo pipefail

# MarkPure 版本同步工具（本地发布准备用）
#
# 版本号统一从根 workspace Cargo.toml 读取，并同步到：
#   1. Cargo.toml                    —— `[workspace.package] version`（权威来源）
#   2. distribution/macos/Info.plist —— .app 的 CFBundleVersion
#   3. Cargo.lock                    —— 所有 workspace crate 条目版本
#
# 用法：
#   ./sync-version.sh 0.2.0    # 同步到指定版本（不带 v 前缀）
#   ./sync-version.sh          # dry-run：打印当前版本

PROJECT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
ROOT_TOML="$PROJECT_DIR/Cargo.toml"
INFO_PLIST="$PROJECT_DIR/distribution/macos/Info.plist"

RED='\033[0;31m'
GREEN='\033[0;32m'
NC='\033[0m'

log_info() { echo -e "${GREEN}[INFO]${NC} $1"; }
log_error() { echo -e "${RED}[ERROR]${NC} $1"; }

current_version() {
    sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT_TOML" | head -n1
}

if [ $# -eq 0 ]; then
    echo "当前版本（Cargo.toml [workspace.package]）：$(current_version)"
    if command -v /usr/libexec/PlistBuddy &>/dev/null; then
        echo "Info.plist：$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$INFO_PLIST" 2>/dev/null || echo '未知')"
    fi
    echo ""
    echo "用法：$0 <版本号>   （例如 $0 0.2.0，不带 v 前缀）"
    exit 0
fi

NEW_VERSION="$1"
if ! [[ "$NEW_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    log_error "版本号格式应为 X.Y.Z（如 0.2.0），收到：$NEW_VERSION"
    exit 1
fi

perl -pi -e 's/^version = "[^"]*"/version = "'"$NEW_VERSION"'"/' "$ROOT_TOML"
log_info "Cargo.toml -> $NEW_VERSION"

if [ -f "$INFO_PLIST" ]; then
    if command -v /usr/libexec/PlistBuddy &>/dev/null; then
        /usr/libexec/PlistBuddy -c "Set :CFBundleVersion $NEW_VERSION" \
                                -c "Set :CFBundleShortVersionString $NEW_VERSION" "$INFO_PLIST"
        log_info "Info.plist -> $NEW_VERSION"
    else
        log_error "非 macOS 环境没有 PlistBuddy，请手动更新 $INFO_PLIST 版本为 $NEW_VERSION"
        exit 1
    fi
fi

LOCK="$PROJECT_DIR/Cargo.lock"
if [ -f "$LOCK" ]; then
    for pkg in markpure mt_core mp_vim mp_typeset mp_editor markdown; do
        perl -0pi -e 's/(name = "'"$pkg"'"\nversion = ")[^"]*(")/${1}'"$NEW_VERSION"'${2}/' "$LOCK"
    done
    log_info "Cargo.lock 已刷新"
else
    log_error "未找到 Cargo.lock"
    exit 1
fi

echo ""
log_info "全部同步到 ${NEW_VERSION}。"
