#!/usr/bin/env bash
# 重いジョブを走らせるか (ready=true か false) を GITHUB_OUTPUT に書く。PR の下書きの印は run を始めた知らせの中身でなく、今の PR に
# 問う: push の直後に下書きを外すと、push の run (知らせの中身は下書き) が下書きを外した run を取り消して残ることがあり、中身で
# 決めると重いジョブが一度も走らないまま緑に見えた (2026-12-22、PR 243)。main の push の重いジョブは、マージの前に PR の run が同じ変更で
# 走らせたものなので走らせず、枠を PR に空ける。合わさった main は毎朝の run が全件で確かめる。毎朝の run と手で起動した run は全てを走らせる。
set -euo pipefail

ready=true
if [ "$GITHUB_EVENT_NAME" = push ]; then
    ready=false
elif [ -n "${PR_NUMBER:-}" ]; then
    ready="$(gh api "repos/$GITHUB_REPOSITORY/pulls/$PR_NUMBER" --jq '.draft | not')"
fi
echo "重いジョブを走らせる: $ready"
echo "ready=$ready" >> "$GITHUB_OUTPUT"
