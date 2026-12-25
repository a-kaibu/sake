#!/bin/sh
# Fetches the SingleStepTests recordings of a real 80386EX in real mode (pinned commit; the
# recorded data is public domain, nothing of it is committed here) and writes one recording in
# EVERY, without the bus cycles, to target/sst/sample. checks/sst (cargo test) runs it.
# "build.sh full" keeps all of them, in target/sst/full (SST_RECORDS=target/sst/full).
set -eu
REV=459d49fbe6280e9ed46fee887b58dacd9cb880ab
EVERY=25
cd "$(dirname "$0")/../.."
case "${1:-sample}" in
  sample) OUT=target/sst/sample ;;
  full) OUT=target/sst/full EVERY=1 ;;
  *) echo "usage: build.sh [sample|full]" >&2; exit 2 ;;
esac
STAMP="$REV $EVERY"
if [ "$(cat "$OUT/stamp" 2>/dev/null)" = "$STAMP" ]; then
  exit 0
fi
SRC=target/sst/src
if [ "$(git -C "$SRC" rev-parse -q --verify HEAD 2>/dev/null)" != "$REV" ]; then
  rm -rf "$SRC"
  git init -q "$SRC"
  git -C "$SRC" -c gc.auto=0 fetch -q --depth 1 https://github.com/SingleStepTests/80386 "$REV"
  git -C "$SRC" -c gc.auto=0 checkout -q FETCH_HEAD
fi
rm -rf "$OUT"
cargo run -q --release --locked --manifest-path checks/sst/Cargo.toml --bin slim -- "$SRC/v1_ex_real_mode" "$OUT" "$EVERY"
echo "$STAMP" > "$OUT/stamp"
