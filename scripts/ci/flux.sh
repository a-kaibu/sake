#!/usr/bin/env bash
# 篩型 (Flux) の検査。
#
# 1. Cargo.toml で固定した revision の Flux を入れる (無ければソースから作る。CI はキャッシュする)。
# 2. [package.metadata.flux] enabled = true の crate を cargo flux で検査し、全て通ることを確かめる。
# 3. 検査器が誤りを検出できることを確かめる: 実際に桁あふれする変更を一つ入れた写しで、
#    cargo flux が失敗しなければならない。
#
# CHECK_BASE に変更前のコミットがあれば、変えたソースと、その crate が依存する crate だけを検査する (scripts/ci/affected.py flux)。検査器が誤りを
# 検出できることは、このファイルを変えたときと毎朝の run (CHECK_BASE が空) で確かめる。
set -euo pipefail

cd "$(dirname "$0")/../.."

rev="$(sed -n 's/^flux-rs = { git = "https:\/\/github.com\/flux-rs\/flux", rev = "\([0-9a-f]*\)" }$/\1/p' Cargo.toml)"
if [ -z "$rev" ]; then
    echo "Cargo.toml に flux-rs の固定した revision が無い" >&2
    exit 1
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
fi

echo "Flux ${rev:0:12}、$("$sysroot/bin/z3" --version)"

crates=()
for manifest in crates/*/Cargo.toml; do
    if grep -q '^\[package.metadata.flux\]' "$manifest" && grep -A2 '^\[package.metadata.flux\]' "$manifest" | grep -q '^enabled = true'; then
        crates+=("$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -1)")
    fi
done
if [ "${#crates[@]}" -eq 0 ]; then
    echo "Flux で検査する crate が一つも無い" >&2
    exit 1
fi
# kome は `cfg(flux)` のときだけ Flux の標準ライブラリの篩型 (flux_core) を読む。その置き場を渡す。
lib="$sysroot/lib"
# 全ての crate を一度の cargo flux で検査する。crate ごとに `-p` で分けて呼ぶと、選んだ crate ごとに依存の features の
# 組が変わり、共通の依存 (sake-wasm など) を何度も検査し直す (sake-wasm 一つで約 5 分、CI で 10 分のうち半分)。
packages=()
for name in "${crates[@]}"; do
    packages+=(-p "$name")
done
chosen=ALL
if [ -n "${CHECK_BASE:-}" ]; then
    chosen="$(python3 -B scripts/ci/affected.py flux "$CHECK_BASE")"
fi
if [ "$chosen" != ALL ]; then
    for path in $chosen; do
        FLUXFLAGS="${FLUXFLAGS:-} -Finclude=glob:$path"
    done
    export FLUXFLAGS
fi
RUSTFLAGS="-L $lib" cargo flux "${packages[@]}"
echo "ok        cargo flux ${crates[*]} ($chosen)"
if [ "$chosen" != ALL ]; then
    exit 0
fi

# 検査器が本物の誤りを検出することの確認。shift の回数 0 の早期の return を、起こらない条件
# (count % 32 は 32 にならない) に変えると、回数 0 で `count - 1` が本当に下へ桁あふれする。
# 検査器はそれを指摘しなければならない (同じ意味の書き換えではなく、実際に壊れる変更で確かめる)。
copy="$(mktemp -d)"
trap 'rm -rf "$copy"' EXIT
git ls-files -z | xargs -0 -I{} cp --parents {} "$copy"
alu="$copy/crates/sake-cpu/src/alu.rs"
sed -i '/^pub const fn shift(/,/^}/ s/^    if count == 0 {$/    if count == 32 {/' "$alu"
if [ "$(sed -n '/^pub const fn shift(/,/^}/p' "$alu" | grep -c '^    if count == 32 {$')" -ne 1 ]; then
    echo "壊す変更を入れられない (alu.rs の shift の回数 0 の扱いが変わった)" >&2
    exit 1
fi
if (cd "$copy" && CARGO_TARGET_DIR="$PWD/target/flux-break" RUSTFLAGS="-L $lib" cargo flux -p sake-cpu > flux.log 2>&1); then
    echo "壊した写しを cargo flux が通した (検査が効いていない)" >&2
    exit 1
fi
if ! grep -q 'arithmetic operation may overflow' "$copy/flux.log"; then
    echo "壊した写しで、期待した桁あふれの指摘が出ない:" >&2
    tail -20 "$copy/flux.log" >&2
    exit 1
fi
echo "ok        壊した写しを cargo flux が拒んだ"
