#!/usr/bin/env bash
# 性能のゲート (scripts/ci/bench.sh) が測る sake_node.wasm と sake を作り、このコミットの成果物として置き場
# (~/.cache/sake-bench-built/<sha>) に残す。main のコミットの分は .github/workflows/prepare.yml が CI のキャッシュへ保存し、後の PR の
# 変更前になる。置き場には一つのコミットの分だけを置く。
set -euo pipefail

cd "$(dirname "$0")/../.."

cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
cargo build -p sake-cli --release --locked
built="${SAKE_BENCH_BUILT:-$HOME/.cache/sake-bench-built}"
head="$(git rev-parse HEAD)"
rm -rf "$built"
mkdir -p "$built/$head"
cp target/wasm32-unknown-unknown/release/sake_node.wasm "$built/$head/sake_node.wasm"
cp target/release/sake "$built/$head/sake"
