#!/usr/bin/env bash
# Windows の実機のジョブ (windows.sh) と、sake の実ホストのジョブ (sake-windows.sh) が読み込む手順: 確かめるゲストだけを作って一覧にし、
# 出力を記録 guest/<名前>.golden と比べる。
#
# ゲストは native-guest (crates/sake-guestbuild) が作る。sake-testkit の sake-guest は全てのゲストを自分に埋め込むので、一つを確かめるだけでも
# 30〜50 秒かかった。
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
native_guest="$(scripts/ci/native-guest.sh)"
# Quiet Cargo output hides where the time between comparison loops goes.
build_timed() {
    local phase="$1" started=$SECONDS status=0
    shift
    "$@" || status=$?
    printf 'windows comparison: %s took %ss (exit %s)\n' "$phase" "$((SECONDS - started))" "$status" >&2
    return "$status"
}

out="target/guest"
# 実機と比べるゲストとその設定は guest/guests.toml だけに書く (native-guest が golden のあるゲストを
# 一覧の順に、名前・実行ファイルの名前・終了コード・sake のコードページ・標準エラーを比べるか・引数の表で出す)。
# CI の Windows の ANSI コードページは 1252 なので、sake の既定 (932) と違う値を読むゲストは sake も 1252 で
# 動かす (cargo test の翻訳した実行も同じ設定。sake-lint の golden-on-windows)。順は意味を持つ (前のゲストの
# 入力が後のゲストの前面の判定に効く)。
declare -A files=() exits=() options=() on_sake=() given=()
# 選んだゲスト $1 と、前に動かすゲストだけを作り、動かす順の一覧を listed に入れて、その設定を覚える。窓のゲストの前には、$2 が --list なら
# 一覧でその前にある窓のゲストの全てを、--near なら初めて入力を送る二つのゲストだけを入れ、--only なら何も入れない。
list_guests() {
    local names name file exit codepage _stderr sake arguments
    local table="target/native-guests.tsv"
    listed=()
    read -ra names <<< "$1"
    "$native_guest" "$2" "$out" "${names[@]}" > "$table"
    while IFS=$'\t' read -r name file exit codepage _stderr sake arguments; do
        listed+=("$name")
        on_sake[$name]="$sake"
        files[$name]="$file"
        exits[$name]="$exit"
        options[$name]="--codepage $codepage"
        given[$name]="$arguments"
    done < "$table"
}

# timeBeginPeriod を呼んで、実際の時刻の長さを測るゲスト。実機では時計の割り込みの間隔を確かめてから動かし、sake の実ホストでは
# 他の組が CPU を使い終わってから一つずつ動かす。
timed='^(mmtimer|sleepgrid|tickcount|waitcycle)$'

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
