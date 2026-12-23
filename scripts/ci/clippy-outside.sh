#!/usr/bin/env bash
# ワークスペースの普段の clippy が見ない Rust を clippy にかける: sake-node の wasm32 の部分と、ワークスペースの外の検査
# (checks/) と fuzz。CHECK_BASE に変更前のコミットがあれば、変えたものだけ。ワークスペースの Cargo.toml・Cargo.lock の変更も、外の
# Cargo.lock だけの変更も見ない (sake に依存を一つ足しただけの PR が、fuzz のために sake の全てを一から検査して 45〜66 秒かけていた): 外の
# Cargo.lock とのずれは sake-lint の outside-locks が見つけ、残りは毎朝の run が確かめる。
set -euo pipefail

cd "$(dirname "$0")/../.."

# `$1` (拡張正規表現) に合う変更があるか、全てを確かめる run か。
changed() {
    [ -z "${CHECK_BASE:-}" ] || git diff --name-only "$(git merge-base "$CHECK_BASE" HEAD)" HEAD | grep -qE "$1"
}

shared='^(rust-toolchain\.toml|clippy\.toml|scripts/ci/clippy-outside\.sh)$'
if changed "^crates/sake-node/|$shared"; then
    rustup target add wasm32-unknown-unknown
    cargo clippy -p sake-node --target wasm32-unknown-unknown --locked -- -D warnings
fi
for dir in checks/arm64-oracle checks/x86-oracle checks/testfloat checks/sst checks/win32-types fuzz; do
    if changed "^$dir/.*\.(rs|toml)$|$shared"; then
        (cd "$dir" && cargo clippy --all-targets --locked -- -D warnings)
    fi
done
