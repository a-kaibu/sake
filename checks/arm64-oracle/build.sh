#!/usr/bin/env bash
# Arm の公式の擬似コード (ASL) から作られた Sail のモデル (rems-project/sail-arm) を、一命令ずつ動かす台
# (model.c) とつないで target/arm64-oracle/model を作る。
#
# 要るもの: gcc、libgmp の開発用のファイル、zlib の開発用のファイル、4 GB ほどのメモリ。四、五分かかる。
# 取って来るものは版を固定し、このリポジトリには置かない (sail-arm は BSD 3-Clause Clear、sail は BSD 2-Clause)。
set -euo pipefail
cd "$(dirname "$0")/../.."
arm=329d5009fe33afcf6fa2cda0e52c1c1ed3d8a1d8
sail=8217b279ef55b3c32e792b9683a75f2ce0cfad29
out=target/arm64-oracle
here=checks/arm64-oracle
stamp="$arm $sail $(sha256sum "$here/model.c" "$here/build.sh" | sha256sum)"
if [ -x "$out/model" ] && [ "$(cat "$out/stamp" 2>/dev/null)" = "$stamp" ]; then
    exit 0
fi
mkdir -p "$out"

fetch() { # 置き場所 リポジトリ 版 道筋
    [ "$(git -C "$out/$1" rev-parse HEAD 2>/dev/null)" = "$3" ] && return
    rm -rf "${out:?}/$1"
    git init -q "$out/$1"
    git -C "$out/$1" sparse-checkout set --no-cone "$4"
    git -C "$out/$1" -c gc.auto=0 fetch -q --depth 1 --filter=blob:none "https://github.com/rems-project/$2" "$3"
    git -C "$out/$1" -c gc.auto=0 checkout -q FETCH_HEAD
}
fetch sail-arm sail-arm "$arm" /arm-v9.4-a/snapshots/c/
fetch sail sail "$sail" /lib/

if [ "$(cat "$out/armv9.stamp" 2>/dev/null)" != "$arm $sail" ]; then
    gzip -dc "$out/sail-arm/arm-v9.4-a/snapshots/c/armv9.c.gz" > "$out/armv9.c"
    gcc -c -O1 -w -DHAVE_SETCONFIG -I "$out/sail/lib" "$out/armv9.c" -o "$out/armv9.o"
    objcopy --redefine-sym main=sail_main "$out/armv9.o"
    echo "$arm $sail" > "$out/armv9.stamp"
fi
# model.c が読み書きするレジスタの型。
{
    echo '#include "sail.h"'
    echo 'struct Bits64 { uint64_t zbits; };'
    grep -m1 '^enum zFeature {' "$out/armv9.c"
    sed -n '/^struct zProcState {/,/^};/p' "$out/armv9.c"
} > "$out/model_types.h"
gcc -O2 -w -DHAVE_SETCONFIG -I "$out" -I "$out/sail/lib" "$here/model.c" "$out/armv9.o" \
    "$out"/sail/lib/{elf,rts,sail,sail_failure}.c -lgmp -lz -o "$out/model"
echo "$stamp" > "$out/stamp"
