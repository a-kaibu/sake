#!/bin/sh
# Fetches the Win32 metadata (win32metadata, MIT) that ships in a pinned windows-bindgen crate to
# target/win32-types and writes crates/sake-win64/src/types/win32.tsv from it. "build.sh check" only
# compares the checked-in table with what the metadata gives, and the layouts with the mingw-w64
# headers (headers.py).
set -eu
VERSION=0.66.0
SHA=81b7ec123a4eadd44d1f44f76804316b477b2537abed9a2ab950b3c54afa1fcf
cd "$(dirname "$0")/../.."
OUT=target/win32-types
TABLE=crates/sake-win64/src/types/win32.tsv
if [ "$(cat "$OUT/stamp" 2>/dev/null)" != "$SHA" ]; then
  rm -rf "$OUT"
  mkdir -p "$OUT"
  curl -sSfL --retry 4 -o "$OUT/crate.tar.gz" "https://static.crates.io/crates/windows-bindgen/windows-bindgen-$VERSION.crate"
  echo "$SHA  $OUT/crate.tar.gz" | sha256sum -c --quiet
  tar -xzf "$OUT/crate.tar.gz" -C "$OUT" --strip-components=2 "windows-bindgen-$VERSION/default/Windows.Win32.winmd"
  echo "$SHA" > "$OUT/stamp"
fi
MADE=$TABLE
if [ "${1:-write}" = check ]; then
  MADE=$OUT/win32-types.tsv
fi
cargo run -q --release --locked --manifest-path checks/win32-types/Cargo.toml -- "$OUT/Windows.Win32.winmd" "$MADE" "$OUT/layouts.h"
if [ "$MADE" != "$TABLE" ]; then
  diff -u "$TABLE" "$MADE"
fi
if [ "${1:-write}" = check ]; then
  python3 checks/win32-types/headers.py "$OUT/layouts.h"
fi
