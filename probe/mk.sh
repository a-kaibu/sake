#!/usr/bin/env bash
# 測定用のゲストを一つ作る (測り終えたら消す)。使い方: probe/mk.sh 名前 出力先
set -e
root=$(cd "$(dirname "$0")/.." && pwd); B=$2; mkdir -p "$B"
L="${SAKE_LLVM_BIN:+$SAKE_LLVM_BIN/}"
for d in kernel32 d3dcompiler_47 d3dx9_35; do "${L}llvm-dlltool" -m i386 -k -d "$root/guest/$d.def" -l "$B/$d.lib"; done
"${L}clang" --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra -Wno-unused-function -I"$root/guest" -c "$root/probe/$1.c" -o "$B/$1.obj"
X="$B/d3dcompiler_47.lib $B/d3dx9_35.lib"; [ "$1" = d3dload ] && X=
MSYS_NO_PATHCONV=1 "${L}lld-link" /nodefaultlib /entry:entry /subsystem:console /SAFESEH:NO "$B/$1.obj" "$B/kernel32.lib" $X "/out:$B/$1.exe"
