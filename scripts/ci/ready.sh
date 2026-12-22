#!/usr/bin/env bash
# 重いジョブを走らせるか (ready=true か false) を GITHUB_OUTPUT に書く。PR の下書きの印は run を始めた知らせの中身でなく、今の PR に
# 問う: push の直後に下書きを外すと、push の run (知らせの中身は下書き) が下書きを外した run を取り消して残ることがあり、中身で
# 決めると重いジョブが一度も走らないまま緑に見えた (2026-12-22、PR 243)。PR でない run (PR_NUMBER が空) は全てを走らせる。
set -euo pipefail

ready=true
if [ -n "${PR_NUMBER:-}" ]; then
    ready="$(gh api "repos/$GITHUB_REPOSITORY/pulls/$PR_NUMBER" --jq '.draft | not')"
fi
echo "重いジョブを走らせる: $ready"
echo "ready=$ready" >> "$GITHUB_OUTPUT"
