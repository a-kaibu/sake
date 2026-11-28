#!/usr/bin/env bash
# 性能のゲート (B5)。Node のホストで試験のゲストを動かし、docs/bench.json の基準と
# docs/memory-budget.json の記憶の予算に比べる (node/bench.mjs)。
#
# ゲートの効き目は最後に確かめる。
set -euo pipefail

cd "$(dirname "$0")/../.."

cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
guests=target/bench/guest
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$guests"
wasm=target/wasm32-unknown-unknown/release/sake_node.wasm

node node/bench.mjs "$wasm" "$guests"

# ゲートが退行を検出できることも確かめる: 呼び返しの数の基準を一つ減らした写し、実行時間の比の
# 下限を測った比より上げた写し、記憶の予算を測った値より下げた写しでは落ちなければならない。
broken="$(mktemp)"
trap 'rm -f "$broken"' EXIT
for change in \
    'bench.scenarios.headless_v8.baseline.helper_calls -= 1' \
    'bench.speedups[0].min = 1000' \
    'bench.scenarios.headless_v8.baseline.engine_bytes += 1'; do
    node -e '
const fs = require("node:fs");
const bench = JSON.parse(fs.readFileSync("docs/bench.json", "utf8"));
eval(process.argv[2]);
fs.writeFileSync(process.argv[1], JSON.stringify(bench));
' "$broken" "$change"
    if SAKE_BENCH="$broken" node node/bench.mjs "$wasm" "$guests" > /dev/null 2>&1; then
        echo "基準を変えた写し ($change) をゲートが通した (ゲートが効いていない)" >&2
        exit 1
    fi
    echo "ok        退行した写し ($change) をゲートが拒んだ"
done
budget="$(mktemp)"
trap 'rm -f "$broken" "$budget"' EXIT
node -e '
const fs = require("node:fs");
const budget = JSON.parse(fs.readFileSync("docs/memory-budget.json", "utf8"));
budget.parts.engine.max_bytes = 1;
fs.writeFileSync(process.argv[1], JSON.stringify(budget));
' "$budget"
if SAKE_BUDGET="$budget" node node/bench.mjs "$wasm" "$guests" > /dev/null 2>&1; then
    echo "Wasm の実行器の予算を 1 バイトにした写しをゲートが通した (予算が効いていない)" >&2
    exit 1
fi
echo "ok        予算を超えた写しをゲートが拒んだ"
