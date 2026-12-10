#!/bin/bash
set -e

# MarkPure Pure-Rust Build Script
# Usage:
#   ./build.sh          - debug build
#   ./build.sh release   - release (optimized) build
#   ./build.sh clean     - clean build artifacts
#   ./build.sh run       - build and run

MODE="${1:-debug}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
NC='\033[0m'

log_info()  { echo -e "${GREEN}[INFO]${NC} $1"; }
log_warn()  { echo -e "${YELLOW}[WARN]${NC} $1"; }
log_error() { echo -e "${RED}[ERROR]${NC} $1"; }

# ---- Clean ----
if [ "$MODE" = "clean" ]; then
    log_info "Cleaning build artifacts..."
    cd "$PROJECT_DIR" && cargo clean
    log_info "Clean done."
    exit 0
fi

# ---- Check dependencies ----
if ! command -v cargo &>/dev/null; then
    log_error "cargo is not installed. Please install Rust toolchain first."
    exit 1
fi

# ---- Step 1: Generate macOS app icons if on macOS ----
if [ "$(uname -s)" = "Darwin" ] && [ -f "$PROJECT_DIR/scripts/gen-icns.sh" ]; then
    log_info "Generating macOS app icons..."
    bash "$PROJECT_DIR/scripts/gen-icns.sh" || log_warn "Icon generation failed, continuing without regenerating icons"
fi

# ---- Step 2: Build pure-Rust GPUI binary ----
CARGO_FLAG=""
if [ "$MODE" = "release" ]; then
    CARGO_FLAG="--release"
    log_info "Building MarkPure pure-Rust GPUI binary (release)..."
else
    log_info "Building MarkPure pure-Rust GPUI binary (debug)..."
fi

cd "$PROJECT_DIR"
cargo build $CARGO_FLAG --bin markpure

if [ "$MODE" = "release" ]; then
    BINARY="$PROJECT_DIR/target/release/markpure"
else
    BINARY="$PROJECT_DIR/target/debug/markpure"
fi

echo ""
log_info "Build complete!"
log_info "Binary: $BINARY"

# ---- Run ----
if [ "$MODE" = "run" ]; then
    log_info "Launching..."
    exec "$BINARY"
fi
