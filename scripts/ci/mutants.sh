#!/bin/sh
# 変異試験の一つの shard を走らせる: scripts/ci/mutants.sh <番号> <shard の数>。
# 全ての変異を scripts/ci/mutants.py の ROTATION 個に分け、週ごとに <shard の数> 個ずつ回して当てる
# (全体の変異は一週で終わる数でない)。台帳 docs/mutants-missed.txt に無い生き残りは mutants.out/missed.txt に、
# 台帳にあるのに捕まった変異は mutants.out/stale.txt に、shard の manifest は mutants.out/manifest.txt に残り、
# 週次の報告 (scripts/ci/weekly-report.sh) が Issue にする。生き残りがあってもこの段は失敗にしない (報告が一か所にまとめる)。
set -eu
shard=${1:?shard の番号}
count=${2:?shard の数}
python3 scripts/ci/mutants.py rotate "$shard" "$count"
touch mutants.out/missed.txt mutants.out/timeout.txt mutants.out/caught.txt mutants.out/unviable.txt mutants.out/stale.txt
# 週次の報告が全ての shard の結果が揃ったことを確かめる manifest: 番号、shard の数、試した変異の数。
tested=$(cat mutants.out/caught.txt mutants.out/missed.txt mutants.out/timeout.txt mutants.out/unviable.txt | grep -c . || true)
echo "$shard $count $tested" > mutants.out/manifest.txt
echo "新しい生き残り $(grep -c . mutants.out/missed.txt || true) 件、時間切れ $(grep -c . mutants.out/timeout.txt || true) 件、台帳から消す $(grep -c . mutants.out/stale.txt || true) 件"
