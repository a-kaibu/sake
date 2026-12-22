#!/usr/bin/env bash
# 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル) を target/fonts に置く。リポジトリには入れない
# (Microsoft のフォント)。sake のシステムのフォントの層の試験と体験版の実行が読む。
#
# 取得元は Microsoft の配布元の「日本語の補助フォント」(Windows 11 24H2 の Language.Fonts.Jpan の cab)。cab と中のファイルの SHA-256 が
# 決めた値と違えば消して止まる。msgothic.ttc は Windows 実機 (808、日本語) のものと同じ SHA-256。meiryo.ttc は 6.51 で、808 の
# 6.52 とは版の番号・cmap・署名だけが違う (寸法・輪郭・命令・送り幅の表の SHA-256 は同じ)。
#
# 点の文字のフォント (.fon。標準のフォントの OEM_FIXED_FONT・SYSTEM_FONT・SYSTEM_FIXED_FONT の、日本語版と西欧の版のファイル) は、
# Microsoft の「Windows PE のアドオン」(Windows 11 の ADK) の winpe.wim から取り出す。cab は 300 MB あるので、揃っていない時だけ取り寄せる。
set -euo pipefail

cd "$(dirname "$0")/../.."

dir="target/fonts"
cab_url='http://dl.delivery.mp.microsoft.com/filestreamingservice/files/b5fb27f5-98b9-45a0-ab13-76b7104c9bc4/public/Microsoft-Windows-LanguageFeatures-Fonts-Jpan-Package~31bf3856ad364e35~amd64~~_0d7d4f813bd170b05318a1deea2e988fbf83c294.cab'
cab_sum='5b676aedbdf50277ab092a59c47ed97ba2da085cf2fe679da625bf18c0a3103c'
pe_url='https://download.microsoft.com/download/17ac4263-5816-4f1b-8131-87c4d5a3331f/adkwinpeaddons/Installers/8686aa39453398c3a04c1edaac29ca7a.cab'
pe_sum='8d05c677d151400f8b96781c1e6fcfe8735f71fcc5bda4afea086aa1e1b0b7a1'
# cab の中の winpe.wim の名前。
pe_wim='fil5f72e8ecdc1570b7c59ebb89c3be8355'
# 名前と SHA-256 (sake-testkit の MACHINE_FONTS と同じ値)。outlines は日本語の補助フォント、dots は winpe.wim のもの。
outlines=(
    'meiryo.ttc 457b306f719a002f1d037b2a3942f2abfa8a55d7bb109bf8950341a3129adb46'
    'msgothic.ttc 4bde3e6392b96910fb59094c6c1a4dbfae18fee78d0bf13dc30616837c4f95db'
)
dots=(
    'jvgafix.fon 03dd51afa043a2124c6e7b88b2216d990adc5684ba0166b753db3979ad9a0a3b'
    'jvgasys.fon c7b31d6d41b52ea093fc845bb51f5fc8bb772b278a0cd8d0dac980dc9e6b08eb'
    'vga932.fon 477213515baaa22b0ffee373e885cc5def232164f14d734212a4c409b2805701'
    'vgafix.fon 57402d1e89dc0d8368cde612d720ab4a6a813bfe5e243e9da2775013e06f2b0f'
    'vgaoem.fon 011326f65e151d83c157ef6fdd23a2d851e8d0f2662d8409ea0b4a142e343a13'
    'vgasys.fon 7baefa14ef8ef2355374d0b5061043dd5f4f8c33ff57680366e4a725f91646f8'
)

# ファイル $1 の SHA-256 が $2 か。
is() {
    [ -f "$1" ] && echo "$2  $1" | sha256sum -c --status
}

# 日本語の補助フォントだけでよい時 (Windows 実機のジョブ。点の文字のフォントは Windows が元から持つ) は `scripts/ci/fonts.sh outlines`。
if [ "${1-}" = outlines ]; then
    dots=()
fi

# 一覧 $2... のファイルが全て $1 に揃っているか。
complete() {
    local at="$1" name sum
    shift
    for font in "$@"; do
        read -r name sum <<< "$font"
        is "$at/$name" "$sum" || return 1
    done
}

# 一覧 $@ のファイルを $work から $dir へ移す。SHA-256 が違えば止まる。
keep() {
    local font name
    if ! complete "$work" "$@"; then
        echo "取り出したフォントの SHA-256 が違う" >&2
        exit 1
    fi
    for font in "$@"; do
        name="${font%% *}"
        mv -f "$work/$name" "$dir/$name"
    done
}

# $1 を $work/$2 に取り寄せる。SHA-256 が $3 と違えば止まる。
fetch() {
    curl -fsSL --retry 4 -o "$work/$2" "$1"
    if ! is "$work/$2" "$3"; then
        echo "$2 の SHA-256 が違う ($1)" >&2
        exit 1
    fi
}

if complete "$dir" "${outlines[@]}" "${dots[@]}"; then
    exit 0
fi

mkdir -p "$dir"
work="$(mktemp -d "$dir/part.XXXXXX")"
trap 'rm -rf "$work"' EXIT

if ! complete "$dir" "${outlines[@]}"; then
    fetch "$cab_url" fonts.cab "$cab_sum"
    if command -v 7z > /dev/null; then
        7z e -y -r -o"$work" "$work/fonts.cab" meiryo.ttc msgothic.ttc > /dev/null
    else
        cabextract -q -d "$work" -F '*meiryo.ttc' -F '*msgothic.ttc' "$work/fonts.cab"
        mv "$work"/*/*.ttc "$work"
    fi
    keep "${outlines[@]}"
fi

if ! complete "$dir" "${dots[@]}"; then
    fetch "$pe_url" winpe.cab "$pe_sum"
    7z e -y -o"$work" "$work/winpe.cab" "$pe_wim" > /dev/null
    rm "$work/winpe.cab"
    members=("${dots[@]%% *}")
    members=("${members[@]/#/Windows/Fonts/}")
    7z e -y -o"$work" "$work/$pe_wim" "${members[@]}" > /dev/null
    keep "${dots[@]}"
fi
