#!/usr/bin/env bash
# main を今の枝に取り込む。台帳 (scripts/ci/ledgers.py の一覧) は項目ごとに合流させるので、別の項目を足した PR どうしは
# 衝突しない。台本は取り込む main のものを使うので、古い枝でも次の一行で動く:
#   git fetch origin main && git show origin/main:scripts/ci/merge-main.sh | bash
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
target="${1:-origin/main}"
tools="$(mktemp -d)"
trap 'rm -rf "$tools"' EXIT
git show "$target:scripts/ci/ledgers.py" > "$tools/ledgers.py"
python3 -B "$tools/ledgers.py" attributes > "$tools/attributes"
git -c core.attributesFile="$tools/attributes" \
    -c merge.sake-ledger.name="台帳の項目ごとの合流" \
    -c merge.sake-ledger.driver="python3 -B '$tools/ledgers.py' merge %O %A %B %P" \
    merge --no-edit "$target"
