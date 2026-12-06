#!/usr/bin/env bash
# 実ゲームの体験版で、参照実行器と翻訳した実行 (baseline・最適化) の結果が同じことを確かめる。
#
# docs/trials.tsv の体験版ごとに: sake-prof fetch で目録から取り (SHA-256 を確かめて展開)、参照実行器で
# sake の記録を作り、その記録を sake-prof replay --cross で baseline と最適化の段で再生する。再生は
# ホストとのやり取りの全て・画面と音の要約・終わり方・命令の数が記録と同じでなければ失敗する。
# 体験版が途中で扱わない API に当たって止まっても、そこまでの実行が同じなら成り立つ。
set -euo pipefail

cache="${SAKE_MIRROR_CACHE:-target/trials}"
work="target/trials-work"
mkdir -p "$cache" "$work"
cargo build --release --locked -p sake-prof
prof="$(pwd)/target/release/sake-prof"

fail=0
while IFS=$'\t' read -r sha codepage steps about; do
  case "$sha" in '#'* | '') continue ;; esac
  echo "== $sha $about"
  listing="$("$prof" fetch "$sha" --cache "$cache")"
  dir="$(printf '%s\n' "$listing" | head -n 1)"
  exes="$(printf '%s\n' "$listing" | tail -n +2 | awk '{ $1 = ""; sub(/^ /, ""); print }' | grep -v '/trial\.exe$')"
  if [ "$(printf '%s\n' "$exes" | grep -c .)" != 1 ]; then
    echo "実行ファイルが一つでない: $exes" >&2
    fail=1
    continue
  fi
  # sake は ASCII の実行ファイルの名前だけを受ける (sake::run::ExeName) ので、同じディレクトリの
  # ASCII の名前の写し (trial.exe) を動かす。展開の仕方で名前の綴りが変わっても記録の形は同じになる。
  exe="$(cd "$(dirname "$exes")" && pwd)/trial.exe"
  cp -f "$exes" "$exe"
  record="$(pwd)/$work/$sha.trace"
  (cd "$(dirname "$exe")" && "$prof" run "$exe" -o "$(dirname "$record")/$sha.reference.sakeprof" --engine reference --codepage "$codepage" --steps "$steps" --record "$record") || true
  for engine in baseline optimizing; do
    if (cd "$(dirname "$exe")" && "$prof" replay "$exe" "$record" -o "$(dirname "$record")/$sha.$engine.sakeprof" --engine "$engine" --cross); then
      echo "ok        $sha $engine は参照実行器と同じ"
    else
      echo "FAIL      $sha $engine が参照実行器と違う" >&2
      fail=1
    fi
  done
done < docs/trials.tsv
exit "$fail"
