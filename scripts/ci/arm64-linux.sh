#!/usr/bin/env bash
# 本物の Arm の Linux (ubuntu-24.04-arm) の上で、同じ実行ファイルの出力と終わり方を sake と比べる
# (crates/sake-linux/tests/arm64.rs と tests/files)。記録 tests/arm64/native.txt と tests/files/arm64.txt は、この道具が書く
# target/tmp の同じ名前のものを写して取り直す (`record` を渡すと、写すところまでする)。
set -euo pipefail

cd "$(dirname "$0")/../.."
rustup target add aarch64-unknown-linux-musl
if [[ "${1:-}" == record ]]; then
    cargo test --locked -p sake-linux --test arm64 this_machine_answers_like_sake || true
    cargo test --locked -p sake-linux --test files this_arm_machine_is_recorded || true
    cp target/tmp/arm64-native.txt crates/sake-linux/tests/arm64/native.txt
    cp target/tmp/arm64-files.txt crates/sake-linux/tests/files/arm64.txt
    exit
fi
# この機械だけの試験は docs/tests-arm64.txt にあるもの。消えても増えても失敗する。
names() {
    cargo test --locked -p sake-linux --test "$1" -- --list | sed -n "s/^\(.*\): test$/sake-linux::$1 \1/p"
}
{ names arm64 | grep ' arm64::native::'; names files | grep '::native::'; } | LC_ALL=C sort | diff docs/tests-arm64.txt -
cargo test --locked -p sake-linux --test arm64 --test files
