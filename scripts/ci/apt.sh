#!/usr/bin/env bash
# Ubuntu の書庫のパッケージを入れる: apt.sh COMMAND PACKAGE...
# COMMAND (実行ファイルの名前かパス) がもうあれば何もしない。
#
# apt は応えの無い鏡を待ち続け、一つのジョブが二十分以上止まったことがある。取り寄せは時間を限って三度まで試し、
# 途中で止めると壊れる組み込みは、全て取り寄せた後に網を使わずに行う。
set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "使い方: apt.sh COMMAND PACKAGE..." >&2
    exit 2
fi
if command -v "$1"; then
    exit 0
fi
shift

# runner に最初から足してある他の書庫も、パッケージの説明の訳も要らない。
apt=(
    apt-get -q
    -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources
    -o Dir::Etc::sourceparts=-
    -o Acquire::Retries=2
    -o Acquire::Languages=none
    -o Acquire::http::Timeout=15
    -o Acquire::https::Timeout=15
)
fetch() {
    sudo timeout -k 5 60 "${apt[@]}" update &&
        sudo timeout -k 5 120 "${apt[@]}" install -y --no-install-recommends --download-only "$@"
}
for try in 1 2 3; do
    if fetch "$@"; then
        sudo "${apt[@]}" install -y --no-install-recommends --no-download "$@"
        exit 0
    fi
    echo "apt の取り寄せに失敗 ($try 度目): $*" >&2
done
exit 1
