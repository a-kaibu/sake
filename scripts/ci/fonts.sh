#!/usr/bin/env bash
# 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル) を target/fonts に置く。リポジトリには入れない
# (Microsoft のフォント)。sake のシステムのフォントの層の試験と体験版の実行が読む。
#
# 取得元は Microsoft の配布元の「日本語の補助フォント」(Windows 11 24H2 の Language.Fonts.Jpan の cab)。cab と中のファイルの SHA-256 が
# 決めた値と違えば消して止まる。msgothic.ttc は Windows 実機 (808、日本語) のものと同じ SHA-256。meiryo.ttc は 6.51 で、808 の
# 6.52 とは版の番号・cmap・署名だけが違う (寸法・輪郭・命令・送り幅の表の SHA-256 は同じ)。
set -euo pipefail

cd "$(dirname "$0")/../.."

dir="target/fonts"
cab_url='http://dl.delivery.mp.microsoft.com/filestreamingservice/files/b5fb27f5-98b9-45a0-ab13-76b7104c9bc4/public/Microsoft-Windows-LanguageFeatures-Fonts-Jpan-Package~31bf3856ad364e35~amd64~~_0d7d4f813bd170b05318a1deea2e988fbf83c294.cab'
cab_sum='5b676aedbdf50277ab092a59c47ed97ba2da085cf2fe679da625bf18c0a3103c'
# 名前と SHA-256 (sake-testkit の MACHINE_FONTS と同じ値)。
fonts=(
    'meiryo.ttc 457b306f719a002f1d037b2a3942f2abfa8a55d7bb109bf8950341a3129adb46'
    'msgothic.ttc 4bde3e6392b96910fb59094c6c1a4dbfae18fee78d0bf13dc30616837c4f95db'
)

# ファイル $1 の SHA-256 が $2 か。
is() {
    [ -f "$1" ] && echo "$2  $1" | sha256sum -c --status
}

# 全てのファイルが $1 に揃っているか。
complete() {
    local name sum
    for font in "${fonts[@]}"; do
        read -r name sum <<< "$font"
        is "$1/$name" "$sum" || return 1
    done
}

if complete "$dir"; then
    exit 0
fi

mkdir -p "$dir"
work="$(mktemp -d "$dir/part.XXXXXX")"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 4 -o "$work/fonts.cab" "$cab_url"
if ! is "$work/fonts.cab" "$cab_sum"; then
    echo "日本語の補助フォントの cab の SHA-256 が違う ($cab_url)" >&2
    exit 1
fi
if command -v 7z > /dev/null; then
    7z e -y -r -o"$work" "$work/fonts.cab" meiryo.ttc msgothic.ttc > /dev/null
else
    cabextract -q -d "$work" -F '*meiryo.ttc' -F '*msgothic.ttc' "$work/fonts.cab"
    mv "$work"/*/*.ttc "$work"
fi
if ! complete "$work"; then
    echo "cab から取り出したフォントの SHA-256 が違う" >&2
    exit 1
fi
for font in "${fonts[@]}"; do
    name="${font%% *}"
    mv -f "$work/$name" "$dir/$name"
done
