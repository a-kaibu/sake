#!/usr/bin/env bash
# cargo-mutants 27.1.0 を入れる。PR と夜間と週次の変異試験が使う。
set -euo pipefail
source "$(dirname "$0")/prebuilt.sh"
install_prebuilt cargo-mutants \
  https://github.com/sourcefrog/cargo-mutants/releases/download/v27.1.0/cargo-mutants-x86_64-unknown-linux-gnu.tar.gz \
  dfe6dc37d0342c891d2829b5a695aa57c2d0edecef7e7d0399a30cc6e206411e \
  f985f265ee3ea3e453aa98b04c52134953911f692f8ce8abf137f3873202a2d0
"${CARGO_HOME:-$HOME/.cargo}/bin/cargo-mutants" mutants --version | grep -Fx 'cargo-mutants 27.1.0'
