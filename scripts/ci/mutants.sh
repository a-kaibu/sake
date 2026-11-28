#!/bin/sh
# 変異試験の一つの shard を走らせる: scripts/ci/mutants.sh <番号> <shard の数>。
# 生き残った変異は mutants.out/missed.txt に、shard の manifest は mutants.out/manifest.txt に残り、
# 週次の報告 (scripts/ci/weekly-report.sh) が Issue にする。生き残りがあってもこの段は失敗にしない (報告が一か所にまとめる)。
set -eu
shard=${1:?shard の番号}
count=${2:?shard の数}
status=0
cargo mutants --workspace --shard "$shard/$count" --no-shuffle || status=$?
# 2: 生き残った変異がある、3: 時間切れがある。どちらも報告に載せる。それ以外は道具の失敗。
case $status in
    0 | 2 | 3) ;;
    *) echo "cargo mutants が失敗した ($status)" >&2; exit "$status" ;;
esac
touch mutants.out/missed.txt mutants.out/timeout.txt mutants.out/caught.txt mutants.out/unviable.txt
# 週次の報告が全ての shard の結果が揃ったことを確かめる manifest: 番号、shard の数、試した変異の数。
tested=$(cat mutants.out/caught.txt mutants.out/missed.txt mutants.out/timeout.txt mutants.out/unviable.txt | grep -c . || true)
echo "$shard $count $tested" > mutants.out/manifest.txt
echo "生き残り $(grep -c . mutants.out/missed.txt || true) 件、時間切れ $(grep -c . mutants.out/timeout.txt || true) 件"
