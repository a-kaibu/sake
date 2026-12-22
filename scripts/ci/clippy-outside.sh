#!/usr/bin/env bash
# ワークスペースの普段の clippy が見ない Rust を clippy にかける: sake-node の wasm32 の部分と、ワークスペースの外の検査
# (checks/) と fuzz。CHECK_BASE に変更前のコミットがあれば、変えたものだけ。
set -euo pipefail

cd "$(dirname "$0")/../.."

# `$1` (拡張正規表現) に合う変更があるか、全てを確かめる run か。
changed() {
    [ -z "${CHECK_BASE:-}" ] || git diff --name-only "$(git merge-base "$CHECK_BASE" HEAD)" HEAD | grep -qE "$1"
}

shared='^(Cargo\.(toml|lock)|rust-toolchain\.toml|clippy\.toml|scripts/ci/clippy-outside\.sh)$'
if changed "^crates/sake-node/|$shared"; then
    rustup target add wasm32-unknown-unknown
    cargo clippy -p sake-node --target wasm32-unknown-unknown --locked -- -D warnings
fi
for dir in checks/arm64-oracle checks/x86-oracle checks/testfloat checks/sst fuzz; do
    if changed "^$dir/|$shared"; then
        (cd "$dir" && cargo clippy --all-targets --locked -- -D warnings)
    fi
done
