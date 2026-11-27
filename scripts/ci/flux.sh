#!/usr/bin/env bash
# 篩型 (Flux) の検査。
#
# 1. Cargo.toml で固定した revision の Flux を入れる (無ければソースから作る。CI はキャッシュする)。
# 2. [package.metadata.flux] enabled = true の crate を cargo flux で検査し、全て通ることを確かめる。
# 3. 検査器が誤りを検出できることを確かめる: 範囲を追えなくする変更を一つ入れた写しで、
#    cargo flux が失敗しなければならない。
set -euo pipefail

cd "$(dirname "$0")/../.."

rev="$(sed -n 's/^flux-rs = { git = "https:\/\/github.com\/flux-rs\/flux", rev = "\([0-9a-f]*\)" }$/\1/p' Cargo.toml)"
if [ -z "$rev" ]; then
    echo "Cargo.toml に flux-rs の固定した revision が無い" >&2
    exit 1
fi

installed="$(sed -n 's/^sha_full = "\([0-9a-f]*\)"$/\1/p' "${FLUX_HOME:-$HOME/.flux}/sysroot/sysroot.toml" 2>/dev/null || true)"
if [ "$installed" != "$rev" ]; then
    src="$(mktemp -d)"
    git clone --quiet https://github.com/flux-rs/flux "$src/flux"
    git -C "$src/flux" checkout --quiet "$rev"
    (cd "$src/flux" && cargo xtask install --bundle-solvers)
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
for name in "${crates[@]}"; do
    cargo flux -p "$name"
    echo "ok        cargo flux -p $name"
done

# 検査器が誤りを検出することの確認。シフトの回数を & 31 で切り詰めると、検査器は回数の範囲を
# 追えず、`count - 1` の下への桁あふれを否定できない。
copy="$(mktemp -d)"
trap 'rm -rf "$copy"' EXIT
git ls-files -z | xargs -0 -I{} cp --parents {} "$copy"
sed -i 's/    let count = count % 32;/    let count = count \& 31;/' "$copy/crates/sake-cpu/src/alu.rs"
if ! grep -q 'let count = count & 31;' "$copy/crates/sake-cpu/src/alu.rs"; then
    echo "壊す変更を入れられない (alu.rs の該当行が変わった)" >&2
    exit 1
fi
if (cd "$copy" && CARGO_TARGET_DIR="$PWD/target/flux-break" cargo flux -p sake-cpu > flux.log 2>&1); then
    echo "壊した写しを cargo flux が通した (検査が効いていない)" >&2
    exit 1
fi
if ! grep -q 'arithmetic operation may underflow' "$copy/flux.log"; then
    echo "壊した写しで、期待した桁あふれの指摘が出ない:" >&2
    tail -20 "$copy/flux.log" >&2
    exit 1
fi
echo "ok        壊した写しを cargo flux が拒んだ"
