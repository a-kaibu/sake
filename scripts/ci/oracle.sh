#!/usr/bin/env bash
# 参照実行器 (32 ビットの sake-cpu と 64 ビットの sake-x64) の命令の意味を、この CPU と比べる。
set -euo pipefail
cd "$(dirname "$0")/../.."
manifest=checks/x86-oracle/Cargo.toml
# root は権限の確かめを全て通るので、root の機械では権限の無い利用者として走らせる (CI の機械と同じ失敗を手元でも見る)。
if [ "$(id -u)" = 0 ]; then
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="setpriv --reuid=65534 --regid=65534 --clear-groups"
fi
cargo test --release --locked --manifest-path "$manifest"
