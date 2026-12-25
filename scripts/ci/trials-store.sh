#!/usr/bin/env bash
# 固定した体験版 (docs/trials.tsv) を GitHub Packages (ghcr.io/<owner>/sake-trials) に置く
# (.github/workflows/trials-store.yml が動かす。外の VN Mirror Archive を読むのはここだけ)。
#
# 行ごとに、層のダイジェストが置き場にあれば何もしない。無ければ (新しく足した行、または欄が空) 目録から落として
# SHA-256 を確かめて展開し (sake prof fetch)、実行ファイルがあることを確かめ、tar.zst に固めてタグ <sha> で置き、
# ダイジェストを出す。docs/trials.tsv のダイジェストと違えば失敗する: 出たダイジェストを docs/trials.tsv に書いて
# コミットする (CI はそのダイジェストの層だけを取る)。
set -euo pipefail

cd "$(dirname "$0")/../.."
repo="${SAKE_TRIALS_REPOSITORY:-$(printf '%s' "${GITHUB_REPOSITORY_OWNER:-a-kaibu}" | tr '[:upper:]' '[:lower:]')/sake-trials}"
cache="${SAKE_MIRROR_CACHE:-target/mirror}"
work="target/trials-store"
mkdir -p "$cache" "$work"

python3 -B scripts/ci/test_trial_store.py
built=""
fail=0
while IFS=$'\t' read -r sha codepage steps engine year exe layer cross screen about; do
  case "$sha" in '#'* | '') continue ;; esac
  if [ "$layer" != - ] && python3 -B scripts/ci/trial_store.py has "$repo" "$layer"; then
    echo "ok        $sha $engine は置き場にある ($layer)"
    continue
  fi
  if [ -z "$built" ]; then
    cargo build --release --locked -p sake-cli
    built=yes
  fi
  # 1 行目が展開したディレクトリ (続く行は実行ファイルの一覧)。head で途中で閉じると書き込みが失敗するので、全て読む。
  fetched="$(target/release/sake prof fetch "$sha" --cache "$cache")"
  dir="${fetched%%$'\n'*}"
  if [ ! -f "$dir/$exe" ]; then
    echo "FAIL      $sha: 実行ファイル $exe が $dir に無い" >&2
    fail=1
    continue
  fi
  archive="$work/$sha.tar.zst"
  python3 -B scripts/ci/trial_store.py pack "$dir" "$archive" > /dev/null
  pushed="$(python3 -B scripts/ci/trial_store.py push "$repo" "$sha" "$archive")"
  rm -f "$archive"
  if [ "$pushed" = "$layer" ]; then
    echo "ok        $sha $engine を置いた ($pushed)"
  else
    echo "FAIL      $sha $engine を置いた。docs/trials.tsv の層の欄を $pushed にしてコミットする" >&2
    echo "$sha	$pushed" >> "$work/pushed.tsv"
    fail=1
  fi
done < docs/trials.tsv
if [ -f "$work/pushed.tsv" ] && [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  { echo "## docs/trials.tsv に書く層のダイジェスト"; echo; echo '```'; cat "$work/pushed.tsv"; echo '```'; } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$fail"
