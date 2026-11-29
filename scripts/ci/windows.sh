#!/usr/bin/env bash
# Windows 実機で縦断シナリオのゲストを動かし、guest/<名前>.golden と終了コード (既定は 42、
# exits に書いたゲストはその値) に一致することを確かめる。guest/<名前>.stderr があれば、標準エラーも
# それと比べる。続けて同じ実行ファイルを sake (実ホスト) でも動かし、同じ結果になることを
# 確かめる (実機・sake の実ホスト・sake の偽ホスト (cargo test) の三者が一致する)。
#
# 先に全てのゲストを実機で確かめてから sake を動かす (実機の出力が golden と違えば、その差を
# 先に全て出す)。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 実機と比べるゲスト。guest/ の全ての .golden がここにある (sake-lint の golden-on-windows)。
guests=(headless window gdi audio input gui ddraw compute tls critsec dll x87 crt slots process environ crtstart seek cp932 stdio printf threadexit jump locale locks atof signal abort amsgexit modules mutex clock dynamic mmtimer image owndc keyboard acp mbcs nls version frame sdlwindow screen cursor joystick heap semaphore track capture calendar tangent folders wavetext)
# sake (実ホスト) へ渡すゲストごとの設定。CI の Windows には仮想の音声装置を入れる
# (scripts/ci/audio-device.ps1) ので、どのゲストも既定の設定 (仮想の装置が一つ) で比べる。
# CI の Windows の ANSI コードページは 1252 なので、sake の既定 (932) と違う値を読むゲストは
# 1252 で動かす (cargo test の翻訳した実行も同じ設定。sake-lint の golden-on-windows)。
declare -A options=([acp]="--codepage 1252" [mbcs]="--codepage 1252" [nls]="--codepage 1252" [version]="--codepage 1252" [frame]="--codepage 1252" [sdlwindow]="--codepage 1252" [screen]="--codepage 1252" [cursor]="--codepage 1252" [joystick]="--codepage 1252" [heap]="--codepage 1252" [semaphore]="--codepage 1252" [track]="--codepage 1252" [capture]="--codepage 1252" [calendar]="--codepage 1252" [tangent]="--codepage 1252" [folders]="--codepage 1252" [wavetext]="--codepage 1252")
# 42 以外の終了コードで終わるゲスト (abort は 3、_amsg_exit は 255)。
declare -A exits=([abort]=3 [amsgexit]=255)

out="target/guest"
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$out"
failed=0

check() {
    local who="$1" name="$2" got="$3" code="$4" err="$5"
    local golden="guest/$name.golden"
    local want="${exits[$name]:-42}"
    if ! cmp -s "$got" "$golden"; then
        echo "$who の $name の出力が $golden と違う:" >&2
        diff "$golden" "$got" >&2 || true
        failed=1
        return
    fi
    if [ -f "guest/$name.stderr" ] && ! cmp -s "$err" "guest/$name.stderr"; then
        echo "$who の $name の標準エラーが guest/$name.stderr と違う:" >&2
        diff "guest/$name.stderr" "$err" >&2 || true
        failed=1
        return
    fi
    if [ "$code" -ne "$want" ]; then
        echo "$who の $name の終了コードが $want でない: $code" >&2
        failed=1
        return
    fi
    echo "ok        $who $name"
}

for name in "${guests[@]}"; do
    set +e
    (cd "$out" && timeout 120 "./$name.exe" > "../windows-$name.txt" 2> "../windows-$name.err")
    code=$?
    set -e
    check "Windows 実機" "$name" "target/windows-$name.txt" "$code" "target/windows-$name.err"
done
if [ "$failed" -ne 0 ]; then
    exit 1
fi

cargo build -q --locked --release -p sake
for name in "${guests[@]}"; do
    set +e
    # shellcheck disable=SC2086
    timeout 120 target/release/sake run "$out/$name.exe" ${options[$name]:-} > "target/sake-$name.txt" 2> "target/sake-$name.err"
    code=$?
    set -e
    check "sake (実ホスト)" "$name" "target/sake-$name.txt" "$code" "target/sake-$name.err"
done
exit "$failed"
