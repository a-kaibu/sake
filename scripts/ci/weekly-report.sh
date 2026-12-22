#!/bin/sh
# 週次の検査の結果を Issue にする: scripts/ci/weekly-report.sh <shard の結果のディレクトリ> <shard の数>。
#
# 各 shard (scripts/ci/mutants.sh) は mutants-<番号>/ に missed.txt・timeout.txt と、自分の番号・shard の
# 数・試した変異の数を書いた manifest.txt を残す。報告は、全ての shard の manifest が揃い、試した
# 変異が合わせて 1 件以上あることを確かめる (揃わない・空の結果は、検査が走っていないので失敗)。
# 生き残った変異 (missed.txt の和)、時間切れの変異、欠けた shard、変異試験のジョブの失敗
# (MUTANTS_RESULT)、台帳にあるのに捕まった変異 (stale.txt の和)、約束の関数の変異試験の失敗 (GUARDS_RESULT)、
# fuzz の失敗 (FUZZ_RESULT)、Arm の公式のモデルとの突き合わせの失敗 (ARM64_RESULT) のどれかがあれば、一つの Issue に書き、1 で終わる。
# どれも無ければ何もしない。WEEKLY_DRY_RUN=1 なら Issue を作らずに本文を標準出力へ書く。
set -eu
dir=${1:?結果のディレクトリ}
shards=${2:?shard の数}
fuzz=${FUZZ_RESULT:?fuzz のジョブの結果 (FUZZ_RESULT)}
arm64=${ARM64_RESULT:?Arm の公式のモデルとの突き合わせのジョブの結果 (ARM64_RESULT)}
mutants=${MUTANTS_RESULT:?変異試験のジョブの結果 (MUTANTS_RESULT)}
missing=""
tested=0
shard=0
while [ "$shard" -lt "$shards" ]; do
    manifest="$dir/mutants-$shard/manifest.txt"
    if [ -f "$manifest" ] && [ "$(cut -d' ' -f1-2 "$manifest")" = "$shard $shards" ]; then
        tested=$((tested + $(cut -d' ' -f3 "$manifest")))
    else
        missing="$missing $shard"
    fi
    shard=$((shard + 1))
done
missed=$(cat "$dir"/mutants-*/missed.txt 2>/dev/null | sort -u)
stale=$(cat "$dir"/mutants-*/stale.txt 2>/dev/null | sort -u)
guards=${GUARDS_RESULT:?約束の関数の変異試験のジョブの結果 (GUARDS_RESULT)}
timeouts=$(cat "$dir"/mutants-*/timeout.txt 2>/dev/null | sort -u)
count=$(printf '%s\n' "$missed" | grep -c . || true)
old=$(printf '%s\n' "$stale" | grep -c . || true)
slow=$(printf '%s\n' "$timeouts" | grep -c . || true)
if [ "$count" -eq 0 ] && [ "$slow" -eq 0 ] && [ -z "$missing" ] && [ "$tested" -gt 0 ] && [ "$fuzz" = success ] && [ "$mutants" = success ] && [ "$old" -eq 0 ] && [ "$guards" = success ] && [ "$arm64" = success ]; then
    echo "変異 $tested 件を試し、生き残った変異も、時間切れも、欠けた shard も、fuzz の失敗も、Arm の公式のモデルとの違いも無い"
    exit 0
fi
body=$(mktemp)
{
    echo "週次の検査 (${RUN_URL:-手元}) の結果。"
    echo
    echo "## 変異試験の実行"
    echo
    echo "試した変異: $tested 件 (shard $shards 個、変異試験のジョブの結果: $mutants)"
    if [ -n "$missing" ]; then
        echo
        echo "結果の揃わない shard:$missing (走っていないか、manifest が無い)"
    fi
    if [ "$tested" -eq 0 ]; then
        echo
        echo "試した変異が 0 件: 変異試験が何も確かめていない"
    fi
    echo
    echo "## 台帳に無い生き残った変異 ($count 件)"
    echo
    echo "変異させても試験が落ちなかった場所。試験 (unit 以外を含む) を足して捕まえる。"
    echo
    printf '%s\n' "$missed" | sed '/^$/d; s/^/- `/; s/$/`/'
    echo
    echo "## 台帳にあるのに捕まった変異 ($old 件)"
    echo
    echo "docs/mutants-missed.txt から消す (台帳は減る一方)。"
    echo
    printf '%s\n' "$stale" | sed '/^$/d; s/^/- `/; s/$/`/'
    echo
    echo "## 約束の関数の変異試験"
    echo
    echo "結果: $guards (docs/guards.toml の守る関数の変異を、約束の試験が全て捕まえるか。失敗なら各 shard のログに生き残りがある)"
    echo
    echo "## 時間切れの変異 ($slow 件)"
    echo
    printf '%s\n' "$timeouts" | sed '/^$/d; s/^/- `/; s/$/`/'
    echo
    echo "## fuzz"
    echo
    echo "結果: $fuzz (失敗なら、実行の成果物に止まった入力がある)"
    echo
    echo "## Arm の公式のモデル"
    echo
    echo "結果: $arm64 (sake-arm64 の参照実行器と、置いてある記録と式。失敗なら arm64 のジョブのログに、違った命令の語と種がある)"
} > "$body"
title="週次の検査: 試した変異 $tested 件、生き残り $count 件、時間切れ $slow 件、欠けた shard$( [ -n "$missing" ] && echo "$missing" || echo " 無し")、fuzz $fuzz ($(date -u +%Y-%m-%d))"
if [ "${WEEKLY_DRY_RUN:-0}" = 1 ]; then
    echo "$title"
    cat "$body"
else
    gh label create weekly --color 5319e7 --description "週次の検査の結果" --force
    gh issue create --title "$title" --body-file "$body" --label weekly
fi
exit 1
