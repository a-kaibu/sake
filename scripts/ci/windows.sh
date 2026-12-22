#!/usr/bin/env bash
# Windows 実機で縦断シナリオのゲストを動かし、guest/<名前>.golden と終了コード (guest/guests.toml の
# exit、既定は 42) に一致することを確かめる。guest/<名前>.stderr があれば、標準エラーも
# それと比べる。続けて同じ実行ファイルを sake (実ホスト) でも動かし、同じ結果になることを
# 確かめる。CI の実機には windows-2025 の測定差分を適用し、sake の実ホスト・偽ホスト
# (cargo test) は共に元の golden と完全一致することを求める。
#
# 先に全てのゲストを実機で確かめてから sake を動かす (実機の出力が golden と違えば、その差を
# 先に全て出す)。
#
# CHECK_BASE に変更前のコミットがあれば、変えたゲストだけを実機で確かめ、sake の実ホストは製品の Windows の部分 (実ホストと
# コマンド) を変えたときだけ、一覧から等間隔に選んだゲストで動かす (scripts/ci/affected.py windows)。毎朝の run は空のまま
# 全てを確かめる。
set -euo pipefail

cd "$(dirname "$0")/../.."
# 既定の Windows の Python は標準出力を 1252 で書き、日本語の行で落ちる。
export PYTHONUTF8=1

# この変更で、実機で確かめるゲストと、sake の実ホストで動かすゲスト (ALL は全て、空は動かさない)。
native=ALL
hosted=ALL
if [ -n "${CHECK_BASE:-}" ]; then
    mkdir -p target
    python -B scripts/ci/affected.py windows "$CHECK_BASE" target/chosen-guests.txt
    native="$(sed -n 's/^native //p' target/chosen-guests.txt)"
    hosted="$(sed -n 's/^sake //p' target/chosen-guests.txt)"
fi
# 機械のフォント (リポジトリに入れない msgothic.ttc と meiryo.ttc) を target/fonts に置く (システムのフォントの層が読む)。
scripts/ci/fonts.sh
# Quiet Cargo output hides where the time between comparison loops goes.
build_timed() {
    local phase="$1" started=$SECONDS status=0
    shift
    "$@" || status=$?
    printf 'windows comparison: %s took %ss (exit %s)\n' "$phase" "$((SECONDS - started))" "$status" >&2
    return "$status"
}

out="target/guest"
# sake と rawread の実ホスト (rawread は製品と同じ依存でビルドし、sake を試験用の依存で作り直さない) は、ゲストの
# ビルドと並べて作る。実機の比較は時刻を測るので、比べ始める前に終わるのを待つ。
# main の run は、sake を動かさないときも作って途中結果に残す (PR は変えた所だけを作り直す)。crate の中の LTO は、変えていない所の
# 機械語まで作り直すので使わない。
build_release() {
    if [ -z "$hosted" ] && [ "${GITHUB_REF:-}" != refs/heads/main ]; then return 0; fi
    export CARGO_PROFILE_RELEASE_LTO=off
    build_timed sake-release-build cargo build -q --locked --release -p sake-cli
    build_timed rawread-release-build cargo build -q --locked --release -p sake-rawread-ci --example rawread-host
}
build_release &
release=$!
build_timed guest-build cargo run -q --locked -p sake-testkit --bin sake-guest -- "$out"
# 実機と比べるゲストとその設定は guest/guests.toml だけに書く (sake-guest --list が golden のあるゲストを
# 一覧の順に、名前・実行ファイルの名前・終了コード・sake のコードページ・標準エラーを比べるかの表で出す)。
# CI の Windows の ANSI コードページは 1252 なので、sake の既定 (932) と違う値を読むゲストは sake も 1252 で
# 動かす (cargo test の翻訳した実行も同じ設定。sake-lint の golden-on-windows)。順は意味を持つ (前のゲストの
# 入力が後のゲストの前面の判定に効く)。
declare -A files=() exits=() options=() on_sake=() given=()
# 選んだゲスト $1 の、動かす順の一覧を listed に入れ、その設定を覚える。窓のゲストの前には、$2 が --list なら一覧でその前にある
# 窓のゲストの全てを、--near なら初めて入力を送るゲストだけを入れる。
list_guests() {
    local names name file exit codepage _stderr sake arguments
    listed=()
    read -ra names <<< "$1"
    while IFS=$'\t' read -r name file exit codepage _stderr sake arguments; do
        listed+=("$name")
        on_sake[$name]="$sake"
        files[$name]="$file"
        exits[$name]="$exit"
        options[$name]="--codepage $codepage"
        given[$name]="$arguments"
    done < <(cargo run -q --locked -p sake-testkit --bin sake-guest -- "$2" "${names[@]}")
    if [ -n "$1" ] && [ "${#listed[@]}" -eq 0 ]; then
        echo "guest/guests.toml に実機と比べるゲスト ($1) が無い" >&2
        exit 1
    fi
}
list_guests "$hosted" --list
sake_guests=("${listed[@]}")
# 実機の終了コードは 32 ビットで読む (bash の $? は下位 8 ビットだけ)。
build_timed exit-code-build cargo build -q --locked -p sake-testkit --bin exit-code
# 失敗しても実機の比較は続け、最後に失敗にする。
released=0
wait "$release" || released=$?
failed=0

# CI の仮想機で実測した差分は Windows 実機だけに適用する。sake は常に元の記録と比較する。
matches_stdout() {
    local who="$1" name="$2" golden="$3" got="$4"
    local profile="scripts/ci/windows-2025/$name.diff"
    if [[ "$who" == "Windows 実機" && "${SAKE_WINDOWS_PROFILE:-}" == windows-2025 && -f "$profile" ]]; then
        python -B scripts/ci/windows_profile.py "$profile" "$golden" "$got"
    else
        cmp -s "$got" "$golden"
    fi
}

# 失敗した実機の時計テストだけ、同じ runner で追加の二標本を採る。
# 追加標本が一致しても、最初の失敗は成功にしない。
sample_native_sleepgrid() {
    local sample stdout stderr code
    for sample in 1 2; do
        stdout="target/windows-sleepgrid-sample-$sample.txt"
        stderr="target/windows-sleepgrid-sample-$sample.err"
        if code=$(timeout 10 target/debug/exit-code sleepgrid "$(exe_of sleepgrid "$out")" "$stdout" "$stderr"); then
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

# 記録と違えば、その差を出して 1 を返す。
check() {
    local who="$1" name="$2" got="$3" code="$4" err="$5"
    local golden="guest/$name.golden"
    local want="${exits[$name]}"
    # sake (実ホスト) の終了コードは、ホストの都合で下位 8 ビットに切り詰める。
    if [ "$who" != "Windows 実機" ]; then
        want=$((want & 255))
    fi
    if ! matches_stdout "$who" "$name" "$golden" "$got"; then
        echo "$who の $name の出力が $golden と違う:" >&2
        diff "$golden" "$got" >&2 || true
        echo "($who の $name の終了コード: $code)" >&2
        if [[ "$who" == "Windows 実機" && "$name" == sleepgrid ]]; then
            sample_native_sleepgrid
        fi
        if [ -s "$err" ]; then
            echo "($who の $name の標準エラー:)" >&2
            cat "$err" >&2
        fi
        return 1
    fi
    if [ -f "guest/$name.stderr" ] && ! cmp -s "$err" "guest/$name.stderr"; then
        echo "$who の $name の標準エラーが guest/$name.stderr と違う:" >&2
        diff "guest/$name.stderr" "$err" >&2 || true
        return 1
    fi
    if [ "$code" != "$want" ]; then
        echo "$who の $name の終了コードが $want でない: $code" >&2
        return 1
    fi
    echo "ok        $who $name"
}

# 一覧の実行ファイルの名前で動かす (ASCII でない名前のゲストもある。sake の試験も同じ名前を付ける)。
exe_of() {
    local name="$1" dir="$2"
    if [ "${files[$name]}" != "$name.exe" ]; then
        cp -f "$dir/$name.exe" "$dir/${files[$name]}"
    fi
    echo "$dir/${files[$name]}"
}

run_native() {
    local name="$1"
    set +e
    code=$(timeout 120 target/debug/exit-code "$name" "$(exe_of "$name" "$out")" "target/windows-$name.txt" "target/windows-$name.err")
    set -e
    code="${code:-時間切れか動かせない}"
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

# listed を順に実機で動かし、$1 (空白区切り。ALL は全て) のうち記録と違ったゲストを differed に入れる。$1 に無いものは、確かめる
# ゲストの前の状態を作るために動かすだけで、比べない (入力を受けたプロセスが既にある二度目の input は、記録と違って当然)。
compare_native() {
    local name
    differed=()
    for name in "${listed[@]}"; do
        if [ "$1" != ALL ] && [[ " $1 " != *" $name "* ]]; then
            run_native "$name"
            continue
        fi
        if [ "$name" = rawread ]; then
            python -B scripts/ci/rawread_replay.py "$(exe_of "$name" "$out")" || differed+=("$name")
            continue
        fi
        if [[ "$name" =~ ^(sleepgrid|tickcount)$ ]]; then run_native_timed "$name"; else run_native "$name"; fi
        check "Windows 実機" "$name" "target/windows-$name.txt" "$code" "target/windows-$name.err" || differed+=("$name")
    done
}

# 選んだゲストは、まず初めの入力だけを前に動かして確かめる。記録と違ったゲストのうち、記録を測ったときには他の窓のゲストも
# 前に動いていたものは、それを全て動かした後で確かめ直す (前のゲストの残した状態が出力に出る)。前に動くゲストが同じなら、
# 確かめ直さずに失敗にする。
if [ "$native" = ALL ]; then
    list_guests ALL --list
    compare_native ALL
else
    list_guests "$native" --near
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
# 実機の環境差があっても sake 側の退行を同じ回で報告する。終了時に両方の失敗を反映する。
if [ "$released" != 0 ]; then
    echo "sake の実ホストをビルドできない" >&2
    exit 1
fi
if [ -z "$hosted" ]; then
    echo "sake の実ホストは変えていないので動かさない"
    exit "$failed"
fi
if [[ " ${sake_guests[*]} " == *" rawread "* ]] && ! python -B scripts/ci/rawread_replay.py "$(exe_of rawread "$out")" --host target/release/examples/rawread-host.exe; then failed=1; fi

# 一覧を `workers` 本に分けた `worker` 番目を sake (実ホスト) で動かす。C:\ は実行ファイルのディレクトリなので、
# 並べて動かすゲストが互いのファイルを見ないように、組ごとに自分の写しで動かす。
workers=4
run_on_sake() {
    local worker="$1" at name code
    local root="target/sake-guest-$worker"
    rm -rf "$root"
    cp -r "$out" "$root"
    for ((at = worker; at < ${#sake_guests[@]}; at += workers)); do
        name="${sake_guests[$at]}"
        # rawread は上で比べた。実機で測った表だけのゲスト (guest/guests.toml の measured_only) は sake が同じ出力を作らない。
        if [ "$name" = rawread ] || [ "${on_sake[$name]}" != sake ]; then continue; fi
        local program=()
        if [ -f "$root/$name.stdin" ]; then program+=(--stdin "$root/$name.stdin"); fi
        if [ "${given[$name]}" != - ]; then
            local arguments
            IFS=$'\x1f' read -ra arguments <<< "${given[$name]}"
            program+=(-- "${arguments[@]}")
        fi
        set +e
        # 機械のフォントは Windows 実機の C:\Windows\Fonts と同じファイル (試験の guests.rs と同じく添える)。書体の一覧は、
        # 比べる記録と同じく実機で測った全て。
        # shellcheck disable=SC2086
        timeout 120 target/release/sake run "$(exe_of "$name" "$root")" --fonts target/fonts --measured-font-list ${options[$name]} "${program[@]}" > "target/sake-$name.txt" 2> "target/sake-$name.err"
        code=$?
        set -e
        check "sake (実ホスト)" "$name" "target/sake-$name.txt" "$code" "target/sake-$name.err" || failed=1
    done
    return "$failed"
}
# 実機の失敗は `failed` に残し、組の中は 0 から数える。
native_failed=$failed
failed=0
runs=()
for ((worker = 0; worker < workers; worker++)); do
    run_on_sake "$worker" > "target/sake-worker-$worker.log" 2>&1 &
    runs+=("$!")
done
for worker in "${!runs[@]}"; do
    wait "${runs[$worker]}" || failed=1
    cat "target/sake-worker-$worker.log"
done
exit "$((failed | native_failed))"
