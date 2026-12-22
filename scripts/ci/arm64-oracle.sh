#!/usr/bin/env bash
# sake-arm64 を Arm の公式の Sail のモデルと突き合わせる: scripts/ci/arm64-oracle.sh <種>。
#
# 1. モデルを作り、乱数の命令と全てのシステムの名前で、参照実行器の答えを比べる (種は実行ごとに変える)。
# 2. 置いてある記録 (model.txt) と、Isla の式 (proofs/spec.rs) を作り直し、変わらないことを確かめる。
set -euo pipefail
cd "$(dirname "$0")/../.."
seed=${1:?乱数の種}
checks/arm64-oracle/build.sh
oracle() {
    cargo run -q --locked --manifest-path checks/arm64-oracle/Cargo.toml -- "$@"
}
oracle compare 4000000 "$seed"
oracle record
checks/arm64-oracle/isla.sh
git diff --exit-code -- crates/sake-arm64
