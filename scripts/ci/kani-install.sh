#!/usr/bin/env bash
# 固定した版の Kani を入れる (キャッシュに在ればそのまま)。
set -euo pipefail

version=0.68.0
if [ "$(cargo kani --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)" != "$version" ]; then
    cargo install --locked kani-verifier --version "$version"
fi
cargo kani setup
