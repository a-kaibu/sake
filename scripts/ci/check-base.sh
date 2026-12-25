#!/usr/bin/env bash
# この run が変更を数え始めるコミット (CHECK_BASE) を GITHUB_ENV と GITHUB_OUTPUT に書く。空なら全ての検査を走らせる。
#
# - PR は、試す合流のコミット (refs/pull/N/merge) の main の側の親から。イベントの pull_request.base.sha は PR を開いたときの古い main の
#   ままのことがあり、それから数えると、後で main に入った他の PR の変更まで確かめ直す。
# - main の push は、最後に成功した main の run のコミットから。失敗した run の後と、待っている間に新しい push に置き換えられた
#   run の後は、その分も合わせて確かめる。
# - 毎朝の run と手で起動した run は空 (全て)。
set -euo pipefail

cd "$(dirname "$0")/../.."

case "$GITHUB_EVENT_NAME" in
    pull_request) base="$(git rev-parse --verify "HEAD^2^{commit}" > /dev/null && git rev-parse "HEAD^1")" ;;
    push)
        base="$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?branch=main&event=push&status=success&per_page=1" --jq '.workflow_runs[0].head_sha // empty')"
        git merge-base --is-ancestor "${base:-none}" HEAD 2>/dev/null || base="$PUSH_BEFORE"
        ;;
    *) base="" ;;
esac
echo "変更の起点: ${base:-なし (全ての検査を走らせる)}"
echo "CHECK_BASE=$base" >> "$GITHUB_ENV"
echo "base=$base" >> "$GITHUB_OUTPUT"
