#!/bin/sh
# 週次の検査の結果を Issue にする: scripts/ci/weekly-report.sh <shard の結果のディレクトリ>。
# 生き残った変異 (各 shard の missed.txt の和)、時間切れの変異、fuzz の失敗 (環境変数 FUZZ_RESULT)
# のどれかがあれば、一つの Issue に書く。どれも無ければ何もしない。
set -eu
dir=${1:?結果のディレクトリ}
missed=$(cat "$dir"/*/missed.txt 2>/dev/null | sort -u)
timeouts=$(cat "$dir"/*/timeout.txt 2>/dev/null | sort -u)
count=$(printf '%s\n' "$missed" | grep -c . || true)
slow=$(printf '%s\n' "$timeouts" | grep -c . || true)
fuzz=${FUZZ_RESULT:-success}
if [ "$count" -eq 0 ] && [ "$slow" -eq 0 ] && [ "$fuzz" = success ]; then
    echo "生き残った変異も、時間切れも、fuzz の失敗も無い"
    exit 0
fi
body=$(mktemp)
{
    echo "週次の検査 (${RUN_URL:-手元}) の結果。"
    echo
    echo "## 生き残った変異 ($count 件)"
    echo
    echo "変異させても試験が落ちなかった場所。試験 (unit 以外を含む) を足して捕まえる。"
    echo
    printf '%s\n' "$missed" | sed '/^$/d; s/^/- `/; s/$/`/'
    echo
    echo "## 時間切れの変異 ($slow 件)"
    echo
    printf '%s\n' "$timeouts" | sed '/^$/d; s/^/- `/; s/$/`/'
    echo
    echo "## fuzz"
    echo
    echo "結果: $fuzz (失敗なら、実行の成果物に止まった入力がある)"
} > "$body"
gh label create weekly --color 5319e7 --description "週次の検査の結果" --force
gh issue create --title "週次の検査: 生き残った変異 $count 件、時間切れ $slow 件、fuzz $fuzz ($(date -u +%Y-%m-%d))" --body-file "$body" --label weekly
