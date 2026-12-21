#!/usr/bin/env bash
# 性能のゲートの変更前のコミット (完全な sha) を書く。SAKE_BENCH_BASE があればそれ、無ければ origin/main との分かれ目、
# HEAD が main の上 (main への push) なら一つ前。scripts/ci/bench.sh と、CI が変更前の成果物のキャッシュを選ぶ段が使う。
set -euo pipefail

cd "$(dirname "$0")/../.."

base="${SAKE_BENCH_BASE:-}"
if [ -z "$base" ]; then
    base="$(git merge-base HEAD origin/main 2>/dev/null || true)"
    if [ -z "$base" ] || [ "$base" = "$(git rev-parse HEAD)" ]; then
        base="HEAD^"
    fi
fi
git cat-file -e "$base^{commit}" 2>/dev/null || git fetch --no-tags --depth=1 origin "$base" >&2
git rev-parse "$base^{commit}"
