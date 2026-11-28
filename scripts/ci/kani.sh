#!/usr/bin/env bash
# Kani の証明を一つずつ動かす (並べて動かすとメモリが足りなくなる)。
#
# crates/sake-cpu/src/proofs.rs の #[kani::proof] を全て数え、どれも成功したことを確かめる。
# 一つも動かなければ失敗する。成功した証明には、docs/proofs.tsv の検証条件と範囲を付けて出す。
# 範囲の書かれていない証明は、成功しても合格にしない。
set -euo pipefail

cd "$(dirname "$0")/../.."

mapfile -t harnesses < <(grep -A3 '^#\[kani::proof\]' crates/sake-cpu/src/proofs.rs | sed -n 's/^fn \([a-z0-9_]*\)().*/\1/p')
if [ "${#harnesses[@]}" -eq 0 ]; then
    echo "証明が一つも見つからない" >&2
    exit 1
fi
if [ "$(grep -c '^#\[kani::proof\]' crates/sake-cpu/src/proofs.rs)" -ne "${#harnesses[@]}" ]; then
    echo "#[kani::proof] の数と、見つけた証明の数が合わない" >&2
    exit 1
fi

# 一つの証明の時間の上限 (秒)。超えた証明は失敗にし、どれが遅いかを出す。全ての証明が
# CI の kani ジョブの時間 (ci.yml の timeout-minutes) に収まるように保つ。
limit=300
for harness in "${harnesses[@]}"; do
    started=$SECONDS
    status=0
    out="$(timeout "$limit" cargo kani -p sake-cpu -Z stubbing --harness "$harness" 2>&1)" || status=$?
    if [ "$status" -eq 124 ]; then
        echo "FAILED    $harness: ${limit} 秒で終わらない (証明を分けるか、範囲を狭めて docs/proofs.tsv に書く)" >&2
        exit 1
    fi
    if echo "$out" | grep -q '^VERIFICATION:- SUCCESSFUL' && echo "$out" | grep -q '1 successfully verified harnesses, 0 failures'; then
        bounds="$(awk -F'\t' -v name="$harness" '$1 == name { print "展開の上限 " $2 "、範囲: " $3 }' docs/proofs.tsv)"
        if [ -z "$bounds" ]; then
            echo "FAILED    $harness: docs/proofs.tsv に検証条件と範囲が無い" >&2
            exit 1
        fi
        echo "ok        $harness ($((SECONDS - started)) 秒、$bounds)"
    else
        echo "FAILED    $harness" >&2
        echo "$out" | tail -60 >&2
        exit 1
    fi
done
echo "${#harnesses[@]} 個の証明が成功した"
