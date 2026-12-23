#!/usr/bin/env bash
# 篩型 (Flux) の検査。
#
# 1. Cargo.toml で固定した revision の Flux を入れる (scripts/ci/flux-tool.sh)。
# 2. [package.metadata.flux] enabled = true の crate を cargo flux で検査し、全て通ることを確かめる。
# 3. 検査器が誤りを検出できることを確かめる: 実際に桁あふれする変更を一つ入れた写しで、
#    cargo flux が失敗しなければならない。
#
# CHECK_BASE に変更前のコミットがあれば、変えたソースのある crate の、変えたソースの関数だけを検査し、残りのソースは篩型だけを使う (scripts/ci/affected.py flux)。検査器が誤りを
# 検出できることは、このファイルを変えたときと毎朝の run (CHECK_BASE が空) で確かめる。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 途中結果を引き継ぐビルドの設定 (scripts/ci/build_cache.py) のうち、Flux の検査器の受けないもの (増分ビルド) と、要らない rustc の包み。
export CARGO_INCREMENTAL=0
unset RUSTC_WRAPPER
scripts/ci/flux-tool.sh
sysroot="${FLUX_HOME:-$HOME/.flux}/sysroot"
# cargo flux の実行ファイルは、flux-main の残したキャッシュ (~/.flux) の中のものを使う。インストールが ~/.cargo/bin にも置く写しは、
# キャッシュを戻した CI には無い。
export PATH="$sysroot/bin:$PATH"
# 途中結果 (target/flux) は、作った検査器とその標準ライブラリの篩型 (-L で渡す) でしか読めない。同じ revision でも作り直すとライブラリの番号が
# 変わり、cargo はそれを知らないので、前の途中結果を使って「crate が見つからない」で止まる。検査器の中身が違えば途中結果を捨てる。
tool="$(cat "$sysroot/bin/flux-driver" "$sysroot"/lib/* | sha256sum | cut -d ' ' -f 1)"
if [ "$(cat target/flux/tool 2>/dev/null)" != "$tool" ]; then
    rm -rf target/flux
    mkdir -p target/flux
    echo "$tool" > target/flux/tool
fi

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
# 変更前のコミットがあれば、変えたソースのある crate だけを選ぶ (一行目が crate、二行目が検査器の旗)。
chosen=ALL
if [ -n "${CHECK_BASE:-}" ]; then
    chosen="$(python3 -B scripts/ci/affected.py flux "$CHECK_BASE")"
fi
if [ "$chosen" != ALL ]; then
    read -r -a crates <<< "${chosen%%$'\n'*}"
    export FLUXFLAGS="${FLUXFLAGS:-} ${chosen#*$'\n'}"
    if [ "${#crates[@]}" -eq 0 ]; then
        echo "変えたソースのある crate に、Flux で検査するものは無い"
        exit 0
    fi
fi
# 選んだ crate を一度の cargo flux で検査する。crate ごとに `-p` で分けて呼ぶと、選んだ crate ごとに依存の features の
# 組が変わり、共通の依存 (sake-wasm など) を何度も検査し直す (sake-wasm 一つで約 5 分、CI で 10 分のうち半分)。
packages=()
for name in "${crates[@]}"; do
    packages+=(-p "$name")
done
RUSTFLAGS="-L $lib" cargo flux "${packages[@]}"
echo "ok        cargo flux ${crates[*]} (${FLUXFLAGS:-})"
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
