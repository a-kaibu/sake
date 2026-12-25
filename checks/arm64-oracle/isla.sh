#!/usr/bin/env bash
# 整数の計算の命令について、公式の Arm の Sail のモデルから Isla で終わりの状態の式を導き、Kani の証明が読む
# crates/sake-arm64/src/proofs/spec.rs に書き出す。
#
# 要るもの: git、cargo、libz3 の開発用のファイル。4 CPU で 15 分ほどかかる。
# 取って来るものは版を固定し、このリポジトリには置かない (Isla は BSD 2-Clause、モデルは BSD 3-Clause Clear)。
set -euo pipefail
cd "$(dirname "$0")/../.."
isla=e9b5d945394277656593a0d429466d7fa0a2b4b3
snapshots=d8b31014643035a3b11071e56ef30001de3f52ab
out=target/arm64-isla
here=checks/arm64-oracle
mkdir -p "$out"

fetch() { # 置き場所 リポジトリ 版 道筋
    [ "$(git -C "$out/$1" rev-parse HEAD 2>/dev/null)" = "$3" ] && return
    rm -rf "${out:?}/$1"
    git init -q "$out/$1"
    git -C "$out/$1" sparse-checkout set --no-cone "$4"
    git -C "$out/$1" -c gc.auto=0 fetch -q --depth 1 --filter=blob:none "https://github.com/rems-project/$2" "$3"
    git -C "$out/$1" -c gc.auto=0 checkout -q FETCH_HEAD
}
fetch isla isla "$isla" '/*'
fetch snapshots isla-snapshots "$snapshots" /armv9p4.ir.gz
(cd "$out/isla" && cargo build --release --locked --bin isla-footprint)
gzip -dc "$out/snapshots/armv9p4.ir.gz" > "$out/armv9p4.ir"
# 命令は語で渡すので、Isla が起動の時に探すアセンブラなどは使わない。
sed 's/"aarch64-linux-gnu-[a-z]*/"true/' "$out/isla/configs/armv9p4.toml" > "$out/armv9p4.toml"

# 記録は語ごとに一つ。固定した版が変われば取り直す。
stamp="$isla $snapshots"
if [ "$(cat "$out/stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$out/records"
fi
mkdir -p "$out/records"
echo "$stamp" > "$out/stamp"
record() { # 語
    [ -s "$out/records/$1.txt" ] && return
    # 足し算とフラグ、条件の判定は、経路を分けずに一つの式にする (-L)。
    "$out/isla/target/release/isla-footprint" -A "$out/armv9p4.ir" -C "$out/armv9p4.toml" -T 1 -i "$1" -e big -x \
        -s --simplify-registers --hide -L AddWithCarry -L ConditionHolds > "$out/records/$1.part"
    mv "$out/records/$1.part" "$out/records/$1.txt"
}
export -f record
export out
python3 -I "$here/isla.py" words | xargs -P 3 -I{} bash -euo pipefail -c 'record {}'
python3 -I "$here/isla.py" rust "$out/records" > "$out/spec.rs"
mv "$out/spec.rs" crates/sake-arm64/src/proofs/spec.rs
