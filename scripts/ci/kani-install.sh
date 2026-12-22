#!/usr/bin/env bash
# 固定した版の Kani を入れる (キャッシュに在ればそのまま)。
#
#   kani-install.sh       入っていなければ入れ、以後の段の cargo を Kani のツールチェーンにする
#   kani-install.sh key   CI のキャッシュの鍵 (`key=…`) を書く
#
# 道具は main の run のジョブ kani-main が残す (PR の run の残すキャッシュは他の PR から見えない)。
set -euo pipefail

version=0.68.0
if [ "${1:-}" = key ]; then
    echo "key=kani-tool-$version"
    exit 0
fi

home="${KANI_HOME:-$HOME/.kani}/kani-$version"
if [ "$(cargo-kani kani --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)" != "$version" ]; then
    cargo install --locked kani-verifier --version "$version"
fi
# setup は、入っていても配布の束を取り寄せ直す (10 秒)。
if [ ! -x "$home/bin/cbmc" ] || [ ! -x "$home/toolchain/bin/cargo" ]; then
    cargo-kani kani setup
fi
# リポジトリの rust-toolchain.toml の版は証明に使わないので、取り寄せない (10 秒)。
if [ -n "${GITHUB_ENV:-}" ]; then
    echo "RUSTUP_TOOLCHAIN=$(cat "$home/rust-toolchain-version")" >> "$GITHUB_ENV"
fi
