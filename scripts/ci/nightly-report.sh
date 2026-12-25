#!/usr/bin/env bash
# 毎朝の検査 (.github/workflows/nightly.yml) の結果を、ラベル nightly の一つの Issue にする。落ちたら、落ちたジョブを開いて
# いる Issue に書き足し (無ければ作り)、全て通れば閉じる。
#
# 使う環境変数: FAILED (true なら落ちたジョブがある)、GH_TOKEN、GITHUB_*。
set -euo pipefail

run="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID"
open="$(gh api "repos/$GITHUB_REPOSITORY/issues?labels=nightly&state=open&per_page=1" --jq '.[0].number // empty')"
if [ "$FAILED" != true ]; then
    if [ -n "$open" ]; then
        gh api "repos/$GITHUB_REPOSITORY/issues/$open/comments" -f body="${GITHUB_SHA} の毎朝の検査が全て通った ($run)。" > /dev/null
        gh api -X PATCH "repos/$GITHUB_REPOSITORY/issues/$open" -f state=closed > /dev/null
    fi
    exit 0
fi
jobs="$(gh api --paginate "repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID/jobs?per_page=100" --jq '.jobs[] | select(.conclusion == "failure" or .conclusion == "timed_out") | "- [\(.name)](\(.html_url))"')"
body="${GITHUB_SHA} の毎朝の全件の検査 ($run) で落ちたジョブ:

$jobs

変異試験が落ちたなら、ログの「生き残り」と「台帳にあるのに捕まった」の行を直す (試験を足すか、docs/mutants-missed.txt から消す)。"
if [ -n "$open" ]; then
    gh api "repos/$GITHUB_REPOSITORY/issues/$open/comments" -f body="$body" > /dev/null
else
    gh label create nightly --repo "$GITHUB_REPOSITORY" --color 5319e7 --description "毎朝の検査の結果" --force
    gh api "repos/$GITHUB_REPOSITORY/issues" -f title="毎朝の検査が失敗 ($(TZ=Asia/Tokyo date +%Y-%m-%d))" -f body="$body" -f 'labels[]=nightly' > /dev/null
fi
