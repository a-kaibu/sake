#!/usr/bin/env bash
# cargo-nextest 0.9.100 を入れる。CI の試験の分割と変異試験が使う。
set -euo pipefail
source "$(dirname "$0")/prebuilt.sh"
install_prebuilt cargo-nextest \
  https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.100/cargo-nextest-0.9.100-x86_64-unknown-linux-gnu.tar.gz \
  de8843f9d4cd72ba7ff3995679536b8a5638ebc8f94848cb988c7549d9dc4e7d \
  ca1a3134c525147449bdf517ce16e46974de7eda34586f7cec46b2629c539200
"${CARGO_HOME:-$HOME/.cargo}/bin/cargo-nextest" nextest --version | grep -Fx 'commit-hash: 7e6129fe2c410ba2b5fd0da0755c61f9f2252b59'
