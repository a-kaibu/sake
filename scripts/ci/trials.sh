#!/usr/bin/env bash
# 実ゲームの体験版で、参照実行器と翻訳した実行 (baseline・最適化) の結果が同じことを確かめる。
#
# docs/trials.tsv の体験版ごとに: sake prof fetch で目録から取り (SHA-256 を確かめて展開)、参照実行器で
# sake の記録を作り、その記録を sake prof replay --cross で baseline と最適化の段で再生する。再生は
# ホストとのやり取りの全て・画面と音の要約・終わり方・命令の数が記録と同じでなければ失敗する。
# 体験版が途中で扱わない API に当たって止まっても、そこまでの実行が同じなら成り立つ。
set -euo pipefail

cache="${SAKE_MIRROR_CACHE:-target/trials}"
work="target/trials-work"
mkdir -p "$cache" "$work"
cargo build --release --locked -p sake-cli
sake="$(pwd)/target/release/sake"

# 全面クリアと終了が必須の試験。終了方法を問わない下記の差分試験とは分ける。
python3 -B scripts/ci/test_sokoban.py
python3 -B scripts/ci/sokoban.py

fail=0
while IFS=$'\t' read -r sha codepage steps about; do
  case "$sha" in '#'* | '') continue ;; esac
  echo "== $sha $about"
  listing="$("$sake" prof fetch "$sha" --cache "$cache")"
  dir="$(printf '%s\n' "$listing" | head -n 1)"
  exes="$(printf '%s\n' "$listing" | tail -n +2 | awk '{ $1 = ""; sub(/^ /, ""); print }')"
  if [ "$(printf '%s\n' "$exes" | grep -c .)" != 1 ]; then
    echo "実行ファイルが一つでない: $exes" >&2
    fail=1
    continue
  fi
  exe="$(cd "$(dirname "$exes")" && pwd)/$(basename "$exes")"
  record="$(pwd)/$work/$sha.trace"
  (cd "$(dirname "$exe")" && "$sake" prof run "$exe" -o "$(dirname "$record")/$sha.reference.sakeprof" --engine reference --codepage "$codepage" --steps "$steps" --record "$record") || true
  for engine in baseline optimizing; do
    if (cd "$(dirname "$exe")" && "$sake" prof replay "$exe" "$record" -o "$(dirname "$record")/$sha.$engine.sakeprof" --engine "$engine" --cross); then
      echo "ok        $sha $engine は参照実行器と同じ"
    else
      echo "FAIL      $sha $engine が参照実行器と違う" >&2
      fail=1
    fi
  done
done < docs/trials.tsv
exit "$fail"
