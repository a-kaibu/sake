#!/usr/bin/env bash
# cargo-nextest 0.9.100 を入れる (配布の実行ファイル。tar と中身の両方のハッシュを確かめる)。cargo install で
# ソースから作ると数分かかる。CI の試験の分割と変異試験が使う。入れた先を GITHUB_PATH に足す。
set -euo pipefail
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
nextest="$bin/cargo-nextest"
binary_sha=ca1a3134c525147449bdf517ce16e46974de7eda34586f7cec46b2629c539200
if ! test -x "$nextest" || ! printf '%s  %s\n' "$binary_sha" "$nextest" | sha256sum --check --status; then
  temp=$(mktemp -d "${RUNNER_TEMP:-/tmp}/nextest.XXXXXX")
  trap 'rm -rf -- "$temp"' EXIT
  archive="$temp/nextest.tar.gz"
  curl --fail --silent --show-error --location --retry 2 --max-time 60 \
    -o "$archive" \
    https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.100/cargo-nextest-0.9.100-x86_64-unknown-linux-gnu.tar.gz
  printf '%s  %s\n' de8843f9d4cd72ba7ff3995679536b8a5638ebc8f94848cb988c7549d9dc4e7d "$archive" \
    | sha256sum --check --status
  tar -xOzf "$archive" cargo-nextest > "$temp/cargo-nextest"
  printf '%s  %s\n' "$binary_sha" "$temp/cargo-nextest" | sha256sum --check --status
  install -D -m 0755 "$temp/cargo-nextest" "$nextest"
fi
"$nextest" nextest --version | grep -Fx 'commit-hash: 7e6129fe2c410ba2b5fd0da0755c61f9f2252b59'
if [[ -n "${GITHUB_PATH:-}" ]]; then
  printf '%s\n' "$bin" >> "$GITHUB_PATH"
fi
