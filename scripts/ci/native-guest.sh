#!/usr/bin/env bash
# ゲストを作って動かす道具 native-guest (crates/sake-guestbuild) の道筋を標準出力へ書く。無ければ作る。
#
# 道具は源のハッシュの名前で target/ に置き、main の run が途中結果に残す。源を変えない PR の Windows のジョブは、Rust のツールチェーンも
# cargo の途中結果も要らない (取り寄せと戻しに 40 秒かかっていた)。
set -euo pipefail

cd "$(dirname "$0")/../.."
key="$(git rev-parse HEAD:crates/sake-guestbuild HEAD:rust-toolchain.toml HEAD:scripts/ci/native-guest.sh | git hash-object --stdin)"
kept="target/native-guest"
tool="$kept/$key.exe"
build="${RUNNER_TEMP:-target}/native-guest-build"
if [ ! -x "$tool" ]; then
    {
        rustup show active-toolchain || rustup toolchain install
        cargo build --locked -p sake-guestbuild --bin native-guest --target-dir "$build"
        # 前の源の道具は二度と使わない。
        rm -rf "$kept"
        mkdir -p "$kept"
        built="$build/debug/native-guest"
        if [ -f "$built.exe" ]; then built="$built.exe"; fi
        cp "$built" "$tool"
    } >&2
fi
echo "$tool"
