#!/usr/bin/env bash
# Windows 実機で縦断シナリオのゲストを動かし、guest/<名前>.golden と終了コード (guest/guests.toml の
# exit、既定は 42) に一致することを確かめる。guest/<名前>.stderr があれば、標準エラーも
# それと比べる。CI の実機には windows-2025 の測定差分を適用する。sake の実ホストは sake-windows.sh が、
# 偽ホスト (cargo test) は試験のジョブが、元の golden と完全一致することを確かめる。
#
# CHECK_BASE に変更前のコミットがあれば、変えたゲストだけを確かめる (scripts/ci/affected.py windows)。毎朝の run は空のまま
# 全てを確かめる。
# shellcheck source=scripts/ci/windows-guests.sh
source "$(dirname "$0")/windows-guests.sh"

failed=0

# 失敗した実機の時計テストだけ、同じ runner で追加の二標本を採る。
# 追加標本が一致しても、最初の失敗は成功にしない。
sample_native_sleepgrid() {
    local sample stdout stderr code
    for sample in 1 2; do
        stdout="target/windows-sleepgrid-sample-$sample.txt"
        stderr="target/windows-sleepgrid-sample-$sample.err"
        if code=$(timeout 10 "$native_guest" --run sleepgrid "$(exe_of sleepgrid "$out")" "$stdout" "$stderr"); then
            echo "Windows sleepgrid sample $sample (exit=$code):" >&2
            if diff -u guest/sleepgrid.golden "$stdout" >&2; then
                echo "  stdout matches the reference" >&2
            fi
            if [ -s "$stderr" ]; then
                cat "$stderr" >&2
            fi
        else
            echo "Windows sleepgrid sample $sample: timed out or failed to launch" >&2
        fi
    done
}

run_native() {
    local name="$1" started=$SECONDS
    set +e
    code=$(timeout 120 "$native_guest" --run "$name" "$(exe_of "$name" "$out")" "target/windows-$name.txt" "target/windows-$name.err")
    set -e
    code="${code:-時間切れか動かせない}"
    printf 'windows comparison: native guest=%s took %ss (exit %s)\n' "$name" "$((SECONDS - started))" "$code" >&2
}

# 既定の分解能を測るゲスト。測る前に既定の間隔へ落ち着くのを待つ。出力が記録と違い、測った直後の間隔が既定でなければ、
# 他のプロセスが時計を細かくしていた無効な測りなので、待ち直して測り直す (三度まで)。間隔が既定のままで違えば測り直さず、
# そのまま失敗にする。
run_native_timed() {
    local name="$1" attempt
    for attempt in 1 2 3; do
        if ! python -B scripts/ci/timer_resolution.py; then
            failed=1
            powercfg //requests >&2 || true
        fi
        run_native "$name"
        if matches_stdout "Windows 実機" "$name" "guest/$name.golden" "target/windows-$name.txt" || python -B scripts/ci/timer_resolution.py --after; then
            return
        fi
        echo "$name の測り $attempt は無効 (測る間に他のプロセスが時計を細かくした)" >&2
    done
}

# 一覧で spi400 より後のゲストの記録は、IME の状態の窓を出さない設定で測った (spi と spi400 の記録は、まだ出す設定の 1 なので、その前に出す設定にする。
# 機械が自分で切っていることがある)。前のゲストの全てを動かさなくても同じ状態になるように、
# その初めの一つの前に切る (scripts/ci/ime_status.py)。
after_spi=" $(sed -n '1,/^name = "spi400"$/!s/^name = "\(.*\)"$/\1/p' guest/guests.toml | tr '\n' ' ')"
ime=shown
settle_ime() {
    if [[ "$1" = spi || "$1" = spi400 ]]; then
        python -B scripts/ci/ime_status.py show
        ime=shown
    fi
    if [ "$ime" = shown ] && [[ "$after_spi" == *" $1 "* ]]; then
        python -B scripts/ci/ime_status.py
        ime=hidden
    fi
}

# listed を順に実機で動かし、$1 (空白区切り。ALL は全て) のうち記録と違ったゲストを differed に入れる。$1 に無いものは、確かめる
# ゲストの前の状態を作るために動かすだけで、比べない (入力を受けたプロセスが既にある二度目の input は、記録と違って当然)。
compare_native() {
    local name
    differed=()
    for name in "${listed[@]}"; do
        settle_ime "$name"
        if [ "$1" != ALL ] && [[ " $1 " != *" $name "* ]]; then
            run_native "$name"
            continue
        fi
        if [ "$name" = rawread ]; then
            python -B scripts/ci/rawread_replay.py "$(exe_of "$name" "$out")" || differed+=("$name")
            continue
        fi
        if [[ "$name" =~ $timed ]]; then run_native_timed "$name"; else run_native "$name"; fi
        check "Windows 実機" "$name" "target/windows-$name.txt" "$code" "target/windows-$name.err" || differed+=("$name")
    done
}

# 初めに入力を送る二つのゲストを、選んだゲストを作る間に別のディレクトリで動かし始める (作るのも動かすのも 10 秒ほどかかる)。選んだゲスト
# がその二つのどれかなら、出力を比べるので、作り終えてから順に動かす。
first_inputs=()
start_first_inputs() {
    local name dir="target/first-inputs" table="target/first-inputs.tsv"
    "$native_guest" --first "$dir" > "$table"
    mapfile -t first_inputs < <(cut -f1 "$table")
    for name in "${first_inputs[@]}"; do
        if [[ " $native " == *" $name "* ]]; then
            first_inputs=()
            return
        fi
    done
    for name in "${first_inputs[@]}"; do
        timeout 120 "$native_guest" --run "$name" "$dir/$name.exe" "target/windows-$name.txt" "target/windows-$name.err" || true
    done > target/first-inputs.codes &
}

# 動かし始めた二つが終わるのを待ち、これから動かす一覧から除く。
finish_first_inputs() {
    local name left=()
    wait
    for name in "${listed[@]}"; do
        if [[ " ${first_inputs[*]} " != *" $name "* ]]; then left+=("$name"); fi
    done
    listed=("${left[@]}")
}

# 選んだゲストは、まず初めに入力を送る二つだけを前に動かして確かめる。記録と違ったゲストのうち、記録を測ったときには他の窓のゲストも
# 前に動いていたものは、それを全て動かした後で確かめ直す (前のゲストの残した状態が出力に出る)。前に動くゲストが同じなら、
# 確かめ直さずに失敗にする。
if [ "$native" = ALL ]; then
    started=$SECONDS
    list_guests ALL --list
    compare_native ALL
    printf 'windows comparison: native-full-prepare-and-compare took %ss\n' "$((SECONDS - started))" >&2
else
    start_first_inputs
    started=$SECONDS
    list_guests "$native" --near
    echo "選んだゲストを作った ($((SECONDS - started)) 秒)"
    finish_first_inputs
    compare_native "$native"
    ordered=()
    for name in "${differed[@]}"; do
        list_guests "$name" --near
        near=${#listed[@]}
        list_guests "$name" --list
        if [ "${#listed[@]}" -gt "$near" ]; then ordered+=("$name"); else failed=1; fi
    done
    differed=()
    if [ "${#ordered[@]}" -gt 0 ]; then
        echo "記録を測ったときと同じ順で確かめ直す: ${ordered[*]}"
        list_guests "${ordered[*]}" --list
        compare_native "${ordered[*]}"
    fi
fi
if [ "${#differed[@]}" -gt 0 ]; then failed=1; fi
exit "$failed"
