#!/usr/bin/env bash
# 参照実行器 (32 ビットの sake-cpu と 64 ビットの sake-x64) の命令の意味を、この CPU と比べる。
# 走る試験の一覧は docs/oracle-tests.toml と同じでなければならない (試験を黙って消さない)。
set -euo pipefail
cd "$(dirname "$0")/../.."
manifest=checks/x86-oracle/Cargo.toml
listed=$(python3 -c 'import tomllib; print("\n".join(tomllib.load(open("docs/oracle-tests.toml", "rb"))["tests"]))')
found=$(cargo test --release --locked --manifest-path "$manifest" -- --list --format terse | sed -n 's/: test$//p' | LC_ALL=C sort)
if [ "$listed" != "$found" ]; then
    echo "docs/oracle-tests.toml と checks/x86-oracle の試験が違う:" >&2
    diff <(echo "$listed") <(echo "$found") >&2 || true
    exit 1
fi
# root は権限の確かめを全て通るので、root の機械では権限の無い利用者として走らせる (CI の機械と同じ失敗を手元でも見る)。
if [ "$(id -u)" = 0 ]; then
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="setpriv --reuid=65534 --regid=65534 --clear-groups"
fi
cargo test --release --locked --manifest-path "$manifest"
