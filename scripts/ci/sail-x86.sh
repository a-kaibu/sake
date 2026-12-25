#!/usr/bin/env bash
# x86 の形式意味論 sail-x86 (MIT) から模型を作り、sake-x64 と同じ無作為な命令を実行させて比べる。
#
#   scripts/ci/sail-x86.sh [置き場]
#
# 置き場 (既定は checks/sail-x86/target) に、Sail の配布、sail-x86 のソース、作った物を残す。模型を C++ にして組むのに約 10 分
# かかるので、CI は置き場を覚えておく。g++ 13 以上、cmake、libgmp-dev が要る。
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p "${1:-checks/sail-x86/target}"
out=$(cd "${1:-checks/sail-x86/target}" && pwd)

sail_url=https://github.com/rems-project/sail/releases/download/0.20.1/sail-Linux-x86_64.tar.gz
sail_sha=aae38b01b582c0df8810d4fd5b2abb19c20bb91b5592deb42a5af443a1085855
model_rev=d457c8b266dccc788d9f382dcd42c069066773ae

if ! test -x "$out/sail/bin/sail"; then
    curl --fail --silent --show-error --location --retry 2 --max-time 120 -o "$out/sail.tar.gz" "$sail_url"
    printf '%s  %s\n' "$sail_sha" "$out/sail.tar.gz" | sha256sum --check --status
    tar -xzf "$out/sail.tar.gz" -C "$out"
fi
export PATH="$out/sail/bin:$PATH"

source=$out/sail-x86
if ! test -d "$source/.git"; then
    git init --quiet "$source"
    git -C "$source" remote add origin https://github.com/shina-lab/sail-x86
fi
if [[ "$(git -C "$source" rev-parse --verify --quiet HEAD || true)" != "$model_rev" ]]; then
    git -C "$source" fetch --quiet --depth 1 origin "$model_rev"
    git -C "$source" checkout --quiet --detach "$model_rev"
fi

build=$out/build
cmake -S "$source" -B "$build" -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$build" --target x86_model --parallel "$(nproc)"

# driver.cpp が模型より新しいときだけ組み直す。
if [[ ! -x "$out/sail-step" || checks/sail-x86/driver.cpp -nt "$out/sail-step" || "$build/usermode-emu/libx86_model.a" -nt "$out/sail-step" ]]; then
    c++ -std=gnu++23 -O3 -flto=auto -Wall -Wextra -Wno-sign-compare -Wno-unused \
        -I"$source/usermode-emu" -I"$source/emu-shared" -I"$build" -isystem "$(sail --dir)/lib" \
        checks/sail-x86/driver.cpp "$build/usermode-emu/libx86_model.a" "$build/libsail_runtime.a" -lgmp -o "$out/sail-step"
fi

cargo clippy --release --locked --manifest-path checks/x86-oracle/Cargo.toml --features sail --all-targets -- -D warnings
SAIL_STEP=$out/sail-step cargo test --release --locked --manifest-path checks/x86-oracle/Cargo.toml --features sail --test sail
