#!/usr/bin/env bash
# Rust source file-size audit: every .rs file must be <= 500 lines.

set -u

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

RUST_MAX=500

errors=0
checked=0

while IFS= read -r file; do
  [ -z "$file" ] && continue
  lines=$(wc -l < "$file" | tr -d ' ')
  if [ "$lines" -gt "$RUST_MAX" ]; then
    echo "❌ $file: $lines lines (limit $RUST_MAX) [Rust]"
    errors=$((errors + 1))
  else
    checked=$((checked + 1))
  fi
done < <(find . -type f -name "*.rs" \
          -not -path './target/*' \
          -not -path './graphify-out/*' \
          -not -path './scripts/*')

if [ "$errors" -gt 0 ]; then
  echo
  echo "$errors Rust file(s) over $RUST_MAX lines. Split them."
  exit 1
fi

echo "✅ $checked Rust file(s) within budget (<= $RUST_MAX lines)"
