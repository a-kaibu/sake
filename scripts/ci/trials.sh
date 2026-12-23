#!/usr/bin/env bash
# 実ゲームの体験版 (docs/trials.tsv) の継続ベンチとプロファイル、実行器どうしの比較。
#
# 体験版は外 (VN Mirror Archive) から取らない。固定した体験版を GitHub Packages (ghcr.io/<owner>/sake-trials) から
# docs/trials.tsv の層のダイジェストで取り (中身で照らす)、target/trials/<sha>/ に展開する (置き場へ置くのは
# .github/workflows/trials-store.yml)。体験版ごとに:
#
# 1. 継続ベンチ: 最適化の段・仮想の時計で動かして記録 (.sakeprof) を書き、summary の数を docs/trial-bench/<sha>.tsv
#    と照らす (scripts/ci/trial_bench.py)。記録・triage の JSON・数は target/trials-out/ に置き、CI が成果物にする。
# 2. 全ての体験版で、参照実行器で cross 欄の命令数までの記録を作り、baseline と最適化の段で再生してホストとの
#    やり取り・画面と音の要約・終わり方・命令の数が全て同じことを確かめる (trace::cross_replay)。
#
#    TRIALS_CROSS=false なら飛ばす (CI は命令の実行に関わるソースを変えたときと毎朝だけ比べる)。TRIALS_CROSS_SHARE=4 なら
#    cross 欄の 4 分の 1 までの頭を比べる (PR と main の push。毎朝の run は全て)。
#
# TRIALS_STAGES=true なら上の 1 と 2 の代わりに、題名の画面が出るか (docs/trial-scenes の台本と Windows の記録) を決めて、台帳
# docs/trial-stages.tsv と照らす (scripts/ci/trial_stages.py。朝の全件検査。TRIAL_STAGES_UPDATE=1 なら台帳を書き直す)。
# 題名の画面までは数十億命令あるので、翻訳を V8 で動かす Node のホスト (node/stage.mjs) を使う (報告は sake prof run --scenes と同じ)。
# 台本の期限は仮想の時刻なので、実時間でも 1 本を TRIAL_STAGES_SECONDS 秒 (既定 600) で止め、着かなかったとする。
#
# TRIAL_BENCH_UPDATE=1 なら基準を書き直す。TRIALS_ONLY は動かす体験版 (sha を空白で区切る。空か ALL なら全て、SAMPLE は一番軽い二本。
# CI は scripts/ci/affected.py trials の選んだもの)。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 機械のフォント (リポジトリに入れない msgothic.ttc と meiryo.ttc) を target/fonts に置く (システムのフォントの層が読む)。
scripts/ci/fonts.sh
repo="${SAKE_TRIALS_REPOSITORY:-$(printf '%s' "${GITHUB_REPOSITORY_OWNER:-a-kaibu}" | tr '[:upper:]' '[:lower:]')/sake-trials}"
games="${SAKE_TRIALS_DIR:-target/trials}"
out="target/trials-out"
# 実行ごとの写し。ゲームは自分のディレクトリへ書く (セーブ・Windows\Temp) ので、取った体験版はそのまま残し、
# 毎回まっさらな写しで動かす (前の実行が書いたものがあると実行が変わり、数が手元と CI で違う)。
runs="target/trials-run"
mkdir -p "$games" "$out" "$runs"

python3 -B scripts/ci/test_trial_store.py
python3 -B scripts/ci/test_trial_bench.py
python3 -B scripts/ci/test_trial_install.py
python3 -B scripts/ci/test_trial_scenes.py
cargo build --release --locked -p sake-cli
sake="$(pwd)/target/release/sake"

# 全面クリアと終了が必須の試験。終了方法を問わない下記の差分試験とは分ける。
python3 -B scripts/ci/test_sokoban.py
python3 -B scripts/ci/sokoban.py

# 動かす体験版の sha を、前後に空白を付けて並べたもの。
chosen=" $(python3 -B scripts/ci/trial_bench.py chosen docs/trials.tsv docs/trial-bench "${TRIALS_ONLY:-}" | tr '\n' ' ')"
export chosen

# 体験版を置き場から取る (取ったダイジェストを体験版のディレクトリの外の <sha>.layer に残し、同じなら取り直さない。
# ディレクトリの中に置くとゲストがファイルの一覧で見て、実行が変わる)。
while IFS=$'\t' read -r sha codepage steps engine year exe layer cross screen about; do
  case "$sha" in '#'* | '') continue ;; esac
  [[ "$chosen" == *" $sha "* ]] || continue
  dir="$games/$sha"
  if [ "$layer" = - ]; then
    # まだ置き場に置いていない行 (trials-store が置いてダイジェストを出す)。手元で展開したものだけで動かす。
    [ -d "$dir" ] || { echo "FAIL      $sha の層がまだ無い (trials-store のダイジェストを docs/trials.tsv に書く)" >&2; exit 1; }
    continue
  fi
  # 取った後に書かれたもの (体験版を直に動かしたゲームのセーブ) があれば、実行が変わるので取り直す。
  if [ "$(cat "$dir.layer" 2>/dev/null)" != "$layer" ] || [ -n "$(find "$dir" -newer "$dir.layer" -print -quit)" ]; then
    rm -rf "$dir"
    python3 -B scripts/ci/trial_store.py pull "$repo" "$layer" "$dir"
    printf '%s' "$layer" > "$dir.layer"
  fi
done < docs/trials.tsv

# 体験版 $1 のまっさらな写しを $runs/$1.$2 に作り、インストーラーで入れる体験版は入れた後の置き方にして
# (docs/trial-installs.tsv)、実行ファイル $3 の絶対パスを出す。
fresh() {
  local sha="$1" kind="$2" exe="$3" work
  work="$runs/$sha.$kind"
  rm -rf "$work"
  mkdir -p "$work"
  cp -a "$games/$sha/." "$work/"
  python3 -B scripts/ci/trial_install.py docs/trial-installs.tsv "$sha" "$work" || return 1
  printf '%s\n' "$(cd "$(dirname "$work/$exe")" && pwd)/$(basename "$exe")"
}
export -f fresh

# 体験版 $1 へ届ける入力の台本の選択肢 (docs/trial-input/<sha>.txt が在るときだけ)。
input_of() {
  local script="$root/docs/trial-input/$1.txt"
  [ ! -f "$script" ] || printf -- '--input\n%s\n' "$script"
}
export -f input_of

root="$(pwd)"
stage_seconds="${TRIAL_STAGES_SECONDS:-600}"
wasm="$root/target/wasm32-unknown-unknown/release/sake_node.wasm"
export sake wasm games out root runs stage_seconds

# 体験版 $1 が題名の画面に着くか (報告は $out/stages/<sha>/report.txt)。着いた画面の絵は成人向けのことがあるので、絵を書く口を持たない node/stage.mjs で動かす。
stage_one() {
  local sha="$1" codepage="$2" screen="$3" exe="$4"
  local path place="$root/$out/stages/$sha"
  [ ! -f "$root/docs/trial-scenes/$sha/excluded.txt" ] || return 0
  rm -rf "$place"
  mkdir -p "$place"
  python3 -B scripts/ci/trial_scenes.py program docs/trials.tsv "docs/trial-scenes/$sha" > "$place/program.txt"
  path="$(fresh "$sha" stages "$exe")" || return 1
  timeout "$stage_seconds" node "$root/node/stage.mjs" "$wasm" "$path" "$root/target/fonts" "$place/program.txt" "$codepage" "$screen" "$place/report.txt" > "$place/run.log" 2>&1 \
    || [ "$?" -ne 124 ] || printf 'late 実時間の上限 %s 秒で止めた\n' "$stage_seconds" > "$place/report.txt"
  rm -rf "$runs/$sha.stages"
}
export -f stage_one
if [ "${TRIALS_STAGES:-}" = true ]; then
  python3 -B scripts/ci/trial_scenes.py check docs/trials.tsv docs/trial-scenes
  cargo build --release --locked -p sake-node --target wasm32-unknown-unknown
  awk -F'\t' '!/^#/ && NF { print $1 "\t" $2 "\t" $9 "\t" $6 }' docs/trials.tsv \
    | awk -F'\t' 'index(ENVIRON["chosen"], " " $1 " ")' \
    | xargs -d '\n' -n 1 -P "$(nproc)" bash -c 'IFS=$'"'"'\t'"'"' read -r sha codepage screen exe <<< "$1"; stage_one "$sha" "$codepage" "$screen" "$exe"' _
  update=()
  [ -n "${TRIAL_STAGES_UPDATE:-}" ] && update=(--update)
  python3 -B scripts/ci/trial_stages.py check docs/trials.tsv docs/trial-scenes "$out/stages" docs/trial-stages.tsv docs/trial-bench "${TRIALS_ONLY:-}" "${update[@]}"
  exit
fi

# 継続ベンチ: 体験版ごとに一つの処理 (CPU の数だけ並べる)。
bench_one() {
  local sha="$1" codepage="$2" steps="$3" screen="$4" exe="$5"
  local path start end input
  mapfile -t input < <(input_of "$sha")
  path="$(fresh "$sha" bench "$exe")" || return 1
  start="$(date +%s.%N)"
  (cd "$(dirname "$path")" && "$sake" prof run "$path" -o "$root/$out/$sha.sakeprof" --engine optimizing --codepage "$codepage" --screen "$screen" --fonts "$root/target/fonts" --steps "$steps" --virtual-clock "${input[@]}" --every 1000000 > "$root/$out/$sha.log" 2>&1) || true
  end="$(date +%s.%N)"
  awk -v a="$start" -v b="$end" 'BEGIN { printf "%.1f\n", b - a }' > "$out/$sha.seconds"
  "$sake" prof summary "$out/$sha.sakeprof" > "$out/$sha.summary"
  "$sake" prof triage "$out/$sha.sakeprof" > "$out/$sha.triage.json"
}
export -f bench_one
rows="$(python3 -B scripts/ci/trial_bench.py steps docs/trials.tsv docs/trial-bench "${TRIALS_ONLY:-}" 1)"
printf '%s\n' "$rows" \
  | xargs -d '\n' -n 1 -P "$(nproc)" bash -c 'IFS=$'"'"'\t'"'"' read -r sha codepage steps screen exe <<< "$1"; bench_one "$sha" "$codepage" "$steps" "$screen" "$exe"' _

fail=0
update=()
[ -n "${TRIAL_BENCH_UPDATE:-}" ] && update=(--update)
python3 -B scripts/ci/trial_bench.py check docs/trials.tsv docs/trial-bench "$out" "${TRIALS_ONLY:-}" "${update[@]}" || fail=1

if [ "${TRIALS_CROSS:-true}" != true ]; then
  exit "$fail"
fi

# 実行器どうしの比較 (全ての体験版。cross 欄の命令数までの頭)。体験版が途中で扱わない API に当たって止まっても、
# そこまでの実行が同じなら成り立つ。体験版ごとに一つの処理 (CPU の数だけ並べる) で、結果は $out/<sha>.cross に置く。
cross_one() {
  local sha="$1" codepage="$2" cross="$3" screen="$4" exe="$5"
  local path record verdict=ok input
  mapfile -t input < <(input_of "$sha")
  path="$(fresh "$sha" record "$exe")" || return 1
  record="$root/$out/$sha.trace"
  (cd "$(dirname "$path")" && "$sake" prof run "$path" -o "$record.reference.sakeprof" --fonts "$root/target/fonts" --engine reference --codepage "$codepage" --screen "$screen" --steps "$cross" --virtual-clock --no-guest "${input[@]}" --record "$record" >/dev/null) || true
  for engine in baseline optimizing; do
    path="$(fresh "$sha" "$engine" "$exe")" || return 1
    if (cd "$(dirname "$path")" && "$sake" prof replay "$path" "$record" -o "$record.$engine.sakeprof" --fonts "$root/target/fonts" --engine "$engine" --no-guest --cross > "$root/$out/$sha.$engine.cross.log" 2>&1); then
      echo "ok        $sha $engine は参照実行器と同じ (頭 $cross 命令)"
    else
      echo "FAIL      $sha $engine が参照実行器と違う ($out/$sha.$engine.cross.log)" >&2
      verdict=FAIL
    fi
  done
  echo "$verdict" > "$root/$out/$sha.cross"
  rm -rf "$runs/$sha.record" "$runs/$sha.baseline" "$runs/$sha.optimizing"
}
export -f cross_one
rows="$(python3 -B scripts/ci/trial_bench.py cross docs/trials.tsv docs/trial-bench "${TRIALS_ONLY:-}" "${TRIALS_CROSS_SHARE:-1}")"
rm -f "$out"/*.cross
printf '%s\n' "$rows" \
  | xargs -d '\n' -n 1 -P "$(nproc)" bash -c 'IFS=$'"'"'\t'"'"' read -r sha codepage cross screen exe <<< "$1"; cross_one "$sha" "$codepage" "$cross" "$screen" "$exe"' _ || true
while IFS=$'\t' read -r sha _ _ _; do
  [ "$(cat "$out/$sha.cross" 2>/dev/null)" = ok ] || { echo "FAIL      $sha を参照実行器と比べ終えていない" >&2; fail=1; }
done <<< "$rows"
exit "$fail"
