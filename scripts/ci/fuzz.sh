#!/bin/sh
# fuzz の一つの対象を決まった時間だけ動かす: scripts/ci/fuzz.sh <対象> [秒]。
# 対象は fuzz/Cargo.toml の [[bin]] (decode、pe、gate、ne)。PE の対象には、試験のゲストの実行ファイル
# と関数を呼ぶ実行ファイルを種として渡す。止まった入力は fuzz/artifacts/<対象>/ に残る。
set -eu
target=${1:?対象}
seconds=${2:-1200}
corpus=fuzz/corpus/$target
mkdir -p "$corpus"
if [ "$target" = pe ]; then
    cargo run -q --locked -p sake-testkit --bin sake-guest -- "$corpus"
    rm -f "$corpus/data.txt"
fi
cd fuzz
cargo fuzz run -O "$target" "corpus/$target" -- -max_total_time="$seconds" -rss_limit_mb=4096 -timeout=30
