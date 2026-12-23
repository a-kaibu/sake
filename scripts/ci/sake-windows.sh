#!/usr/bin/env bash
# Windows で、縦断シナリオのゲストを sake の実ホストで動かし、実機の記録 guest/<名前>.golden と完全に一致することを確かめる。
#
# CHECK_BASE に変更前のコミットがあれば、製品の Windows の部分 (sake-host-native) を変えたときだけ、一覧から等間隔に選んだゲストを
# 動かす (scripts/ci/affected.py windows)。main の run は、動かさないときも作って途中結果に残す。毎朝の run は空のまま全てを確かめる。
# shellcheck source=scripts/ci/windows-guests.sh
source "$(dirname "$0")/windows-guests.sh"

# 機械のフォント (リポジトリに入れない msgothic.ttc と meiryo.ttc) を target/fonts に置く (システムのフォントの層が読む)。
scripts/ci/fonts.sh
# rawread は製品と同じ依存でビルドし、sake を試験用の依存で作り直さない。crate の中の LTO は、変えていない所の機械語まで作り直すので使わない。
export CARGO_PROFILE_RELEASE_LTO=off
build_timed sake-release-build cargo build -q --locked --release -p sake-cli
build_timed rawread-release-build cargo build -q --locked --release -p sake-rawread-ci --example rawread-host
if [ -z "$hosted" ]; then
    echo "sake の実ホストは変えていないので動かさない"
    exit 0
fi
guest_build_started=$SECONDS
list_guests "$hosted" --only
printf 'windows comparison: hosted-guest-prepare took %ss\n' "$((SECONDS - guest_build_started))" >&2
sake_guests=("${listed[@]}")
failed=0
if [[ " ${sake_guests[*]} " == *" rawread "* ]] && ! python -B scripts/ci/rawread_replay.py "$(exe_of rawread "$out")" --host target/release/examples/rawread-host.exe; then failed=1; fi

# 三つ目からの引数のゲストを `workers` 本に分けた `worker` 番目を sake (実ホスト) で動かす。C:\ は実行ファイルのディレクトリなので、
# 並べて動かすゲストが互いのファイルを見ないように、組ごとに自分の写しで動かす。
run_on_sake() {
    local worker="$1" workers="$2" at name code started worker_started=$SECONDS
    local guests=("${@:3}")
    local root="target/sake-guest-$worker"
    rm -rf "$root"
    cp -r "$out" "$root"
    printf 'windows comparison: host-worker-%s prepare took %ss\n' "$worker" "$((SECONDS - worker_started))" >&2
    for ((at = worker; at < ${#guests[@]}; at += workers)); do
        name="${guests[$at]}"
        # rawread は上で比べた。実機で測った表だけのゲスト (guest/guests.toml の measured_only) は sake が同じ出力を作らない。
        if [ "$name" = rawread ] || [ "${on_sake[$name]}" != sake ]; then continue; fi
        local program=()
        if [ -f "$root/$name.stdin" ]; then program+=(--stdin "$root/$name.stdin"); fi
        if [ "${given[$name]}" != - ]; then
            local arguments
            IFS=$'\x1f' read -ra arguments <<< "${given[$name]}"
            program+=(-- "${arguments[@]}")
        fi
        started=$SECONDS
        set +e
        # 機械のフォントは Windows 実機の C:\Windows\Fonts と同じファイル (試験の guests.rs と同じく添える)。書体の一覧は、
        # 比べる記録と同じく実機で測った全て。
        # shellcheck disable=SC2086
        timeout 120 target/release/sake run "$(exe_of "$name" "$root")" --fonts target/fonts --measured-font-list ${options[$name]} "${program[@]}" > "target/sake-$name.txt" 2> "target/sake-$name.err"
        code=$?
        set -e
        printf 'windows comparison: host guest=%s worker=%s took %ss (exit %s)\n' "$name" "$worker" "$((SECONDS - started))" "$code" >&2
        check "sake (実ホスト)" "$name" "target/sake-$name.txt" "$code" "target/sake-$name.err" || failed=1
    done
    printf 'windows comparison: host-worker-%s total took %ss\n' "$worker" "$((SECONDS - worker_started))" >&2
    return "$failed"
}
# 組の中は 0 から数える。
rawread_failed=$failed
failed=0
runs=()
workers=4
together=()
alone=()
for name in "${sake_guests[@]}"; do
    if [[ "$name" =~ $timed ]]; then alone+=("$name"); else together+=("$name"); fi
done
for ((worker = 0; worker < workers; worker++)); do
    run_on_sake "$worker" "$workers" "${together[@]}" > "target/sake-worker-$worker.log" 2>&1 &
    runs+=("$!")
done
for worker in "${!runs[@]}"; do
    wait "${runs[$worker]}" || failed=1
    cat "target/sake-worker-$worker.log"
done
run_on_sake 0 1 "${alone[@]}" || failed=1
exit "$((failed | rawread_failed))"
