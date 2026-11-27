#!/usr/bin/env bash
# 全ての試験を動かす。試験を外す属性は sake-lint の no-skipped-tests が拒否し、
# ここでは無視・絞り込みが 0 であることを出力と照合する。
set -euo pipefail

cd "$(dirname "$0")/../.."

mkdir -p target
log="target/test-output.txt"
cargo test --workspace --locked 2>&1 | tee "$log"
if grep -E 'test result: .* [1-9][0-9]* (ignored|filtered out)' "$log"; then
    echo "走らなかった試験がある" >&2
    exit 1
fi
if ! grep -q 'test result: ok' "$log"; then
    echo "試験が一つも走っていない" >&2
    exit 1
fi
