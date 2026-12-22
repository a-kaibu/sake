#!/usr/bin/env bash
# 本物の Arm の Linux (ubuntu-24.04-arm) の上で、同じ実行ファイルの出力と終わり方を sake と比べる
# (crates/sake-linux/tests/arm64.rs)。記録 crates/sake-linux/tests/arm64/native.txt は、この道具が書く
# target/tmp/arm64-native.txt を写して取り直す (`record` を渡すと、写すところまでする)。
set -euo pipefail

cd "$(dirname "$0")/../.."
rustup target add aarch64-unknown-linux-musl
if [[ "${1:-}" == record ]]; then
    cargo test --locked -p sake-linux --test arm64 this_machine_answers_like_sake || true
    cp target/tmp/arm64-native.txt crates/sake-linux/tests/arm64/native.txt
    exit
fi
# この機械だけの試験は docs/tests-arm64.txt にあるもの。消えても増えても失敗する。
cargo test --locked -p sake-linux --test arm64 -- --list | sed -n 's/^\(arm64::native::.*\): test$/sake-linux::arm64 \1/p' | LC_ALL=C sort | diff docs/tests-arm64.txt -
cargo test --locked -p sake-linux --test arm64
