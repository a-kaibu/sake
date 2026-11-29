#!/usr/bin/env bash
# Windows 実機で縦断シナリオのゲストを動かし、guest/<名前>.golden と終了コード 42 に一致する
# ことを確かめる。続けて同じ実行ファイルを sake (実ホスト) でも動かし、同じ結果になることを
# 確かめる (実機・sake の実ホスト・sake の偽ホスト (cargo test) の三者が一致する)。
#
# 先に全てのゲストを実機で確かめてから sake を動かす (実機の出力が golden と違えば、その差を
# 先に全て出す)。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 実機と比べるゲスト。guest/ の全ての .golden がここにある (sake-lint の golden-on-windows)。
guests=(headless window gdi audio input gui ddraw compute tls critsec dll x87 crt slots process environ crtstart seek cp932 stdio printf threadexit jump locale locks atof)
# sake (実ホスト) へ渡すゲストごとの設定。CI の Windows には仮想の音声装置を入れる
# (scripts/ci/audio-device.ps1) ので、どのゲストも既定の設定 (仮想の装置が一つ) で比べる。
declare -A options=()

out="target/guest"
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$out"
failed=0

check() {
    local who="$1" name="$2" got="$3" code="$4"
    local golden="guest/$name.golden"
    if ! cmp -s "$got" "$golden"; then
        echo "$who の $name の出力が $golden と違う:" >&2
        diff "$golden" "$got" >&2 || true
        failed=1
        return
    fi
    if [ "$code" -ne 42 ]; then
        echo "$who の $name の終了コードが 42 でない: $code" >&2
        failed=1
        return
    fi
    echo "ok        $who $name"
}

for name in "${guests[@]}"; do
    set +e
    (cd "$out" && timeout 120 "./$name.exe" > "../windows-$name.txt")
    code=$?
    set -e
    check "Windows 実機" "$name" "target/windows-$name.txt" "$code"
done
if [ "$failed" -ne 0 ]; then
    exit 1
fi

cargo build -q --locked --release -p sake
for name in "${guests[@]}"; do
    set +e
    # shellcheck disable=SC2086
    timeout 120 target/release/sake run "$out/$name.exe" ${options[$name]:-} > "target/sake-$name.txt"
    code=$?
    set -e
    check "sake (実ホスト)" "$name" "target/sake-$name.txt" "$code"
done
exit "$failed"
