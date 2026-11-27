#!/usr/bin/env bash
# Windows 実機で縦断シナリオのゲストを動かし、guest/headless.golden と終了コード 42 に一致する
# ことを確かめる。続けて同じ実行ファイルを sake (実ホスト) でも動かし、同じ結果になることを
# 確かめる (実機・sake の実ホスト・sake の偽ホスト (cargo test) の三者が一致する)。
set -euo pipefail

cd "$(dirname "$0")/../.."

out="target/guest"
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$out"
golden="guest/headless.golden"

check() {
    local who="$1" got="$2" code="$3"
    if ! cmp -s "$got" "$golden"; then
        echo "$who の出力が $golden と違う:" >&2
        diff "$golden" "$got" >&2 || true
        exit 1
    fi
    if [ "$code" -ne 42 ]; then
        echo "$who の終了コードが 42 でない: $code" >&2
        exit 1
    fi
    echo "ok        $who"
}

set +e
(cd "$out" && ./headless.exe > ../windows.txt)
code=$?
set -e
check "Windows 実機" target/windows.txt "$code"

cargo build -q --locked --release -p sake
set +e
target/release/sake run "$out/headless.exe" > target/sake.txt
code=$?
set -e
check "sake (実ホスト)" target/sake.txt "$code"
