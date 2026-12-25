#!/usr/bin/env bash
# z3 4.15.3 を入れる (Flux に同梱の版と同じ)。Guest SSA の翻訳の検証の試験と変異試験が使う。apt の z3 は版が古く、
# 取得に 98 秒かかった実行がある。
set -euo pipefail
source "$(dirname "$0")/prebuilt.sh"
install_prebuilt z3 \
  https://github.com/Z3Prover/z3/releases/download/z3-4.15.3/z3-4.15.3-x64-glibc-2.39.zip \
  94549c5e31a75b9c543fe6eea8f32927054765c2e92e696d2d6dde0eedf348a1 \
  80ee070b8ffc2fa964b0b879250b2110c47f84c1256a1f9ab76fc7cf95e46292 \
  z3-4.15.3-x64-glibc-2.39/bin/z3
"${CARGO_HOME:-$HOME/.cargo}/bin/z3" --version | grep -Fx 'Z3 version 4.15.3 - 64 bit'
