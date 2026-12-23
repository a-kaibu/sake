#!/usr/bin/env bash
# 篩型の検査器 (Flux) を、Cargo.toml で固定した revision で入れる。無ければソースから作る (CI で約 3 分半)。
#
#   flux-tool.sh       入っていなければ入れる
#   flux-tool.sh key   CI のキャッシュの鍵 (`key=…`) を書く
#
# PR の run の残すキャッシュは他の PR から見えない。main の run のジョブ flux-main が、無いとき (消されたときと revision を変えたとき) に
# 作って残す。鍵には、このファイルの注釈を入れない。
set -euo pipefail

cd "$(dirname "$0")/../.."

rev="$(sed -n 's/^flux-rs = { git = "https:\/\/github.com\/flux-rs\/flux", rev = "\([0-9a-f]*\)" }$/\1/p' Cargo.toml)"
if [ -z "$rev" ]; then
    echo "Cargo.toml に flux-rs の固定した revision が無い" >&2
    exit 1
fi
if [ "${1:-}" = key ]; then
    made="$(cat rust-toolchain.toml <(grep -v '^ *#' scripts/ci/flux-tool.sh) | sha256sum | cut -c1-12)"
    echo "key=flux-tool-$rev-$made"
    exit 0
fi

sysroot="${FLUX_HOME:-$HOME/.flux}/sysroot"
installed="$(sed -n 's/^sha_full = "\([0-9a-f]*\)"$/\1/p' "$sysroot/sysroot.toml" 2>/dev/null || true)"
# ソルバー (z3・fixpoint) は Flux に同梱したものだけを使う。無いまま残ったキャッシュは PATH の別の版を使い、同じ検査が
# 何十倍も遅くなりうる。
if [ "$installed" != "$rev" ] || [ ! -x "$sysroot/bin/z3" ] || [ ! -x "$sysroot/bin/fixpoint" ]; then
    src="$(mktemp -d)"
    git clone --quiet https://github.com/flux-rs/flux "$src/flux"
    git -C "$src/flux" checkout --quiet "$rev"
    (cd "$src/flux" && cargo xtask install --bundle-solvers)
    # 検査器を作るときだけ要る部品 (rustc-dev など) を外す。開いて 1.5 GB のうち 0.9 GB を占め、CI の置き場 (10 GB) を溢れさせていた。
    made="$(sed -n 's/^toolchain = "\(.*\)"$/\1/p' "$sysroot/sysroot.toml")"
    mapfile -t extra < <(rustup component list --toolchain "$made" --installed | grep -Ev '^(cargo|rustc|rust-std)-(x86_64|aarch64)-')
    rustup component remove --toolchain "$made" "${extra[@]}"
fi
echo "Flux ${rev:0:12}、$("$sysroot/bin/z3" --version)"
