#!/usr/bin/env bash
# 性能のゲート (B5)。Node のホストで試験のゲストを動かし、docs/bench.json の基準と
# docs/memory-budget.json の記憶の予算に比べる (node/bench.mjs)。
#
# ゲートが退行を検出できることも確かめる: 呼び返しの数の基準を一つ減らした写しでは
# 落ちなければならない。
set -euo pipefail

cd "$(dirname "$0")/../.."

cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
guests=target/bench/guest
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$guests"
wasm=target/wasm32-unknown-unknown/release/sake_node.wasm

node node/bench.mjs "$wasm" "$guests"

broken="$(mktemp)"
trap 'rm -f "$broken"' EXIT
node -e '
const fs = require("node:fs");
const bench = JSON.parse(fs.readFileSync("docs/bench.json", "utf8"));
bench.scenarios.headless_v8.baseline.helper_calls -= 1;
fs.writeFileSync(process.argv[1], JSON.stringify(bench));
' "$broken"
if SAKE_BENCH="$broken" node node/bench.mjs "$wasm" "$guests" > /dev/null 2>&1; then
    echo "呼び返しを増やした基準の写しをゲートが通した (ゲートが効いていない)" >&2
    exit 1
fi
echo "ok        退行した写しをゲートが拒んだ"
