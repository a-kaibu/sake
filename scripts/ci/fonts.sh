#!/usr/bin/env bash
# 機械のフォント (Windows の C:\Windows\Fonts と同じファイル) を target/fonts に置く。リポジトリには入れない
# (Microsoft のフォント)。sake のシステムのフォントの層の試験と体験版の実行が読む。中身は Windows 実機
# (808、日本語) の msgothic.ttc と同じ SHA-256 のものだけを受け入れる (違えば消して止まる)。
set -euo pipefail

cd "$(dirname "$0")/../.."

dir="target/fonts"
mkdir -p "$dir"
# 名前・取得元・SHA-256 (Windows 実機の C:\Windows\Fonts のファイルと同じ値)。
while read -r name url sum; do
    file="$dir/$name"
    if [ ! -f "$file" ] || ! echo "$sum  $file" | sha256sum -c --status; then
        curl -fsSL --retry 4 -o "$file.part" "$url"
        if ! echo "$sum  $file.part" | sha256sum -c --status; then
            rm -f "$file.part"
            echo "$name の SHA-256 が Windows 実機のものと違う ($url)" >&2
            exit 1
        fi
        mv "$file.part" "$file"
    fi
done <<'LIST'
msgothic.ttc https://raw.githubusercontent.com/FSKiller/Microsoft-Fonts/main/msgothic.ttc 4bde3e6392b96910fb59094c6c1a4dbfae18fee78d0bf13dc30616837c4f95db
LIST
