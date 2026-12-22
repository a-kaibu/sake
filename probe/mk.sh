#!/usr/bin/env bash
set -e
root=$(cd "$(dirname "$0")/.." && pwd); B=$2; mkdir -p "$B"; L="${SAKE_LLVM_BIN:+$SAKE_LLVM_BIN/}"
"${L}llvm-dlltool" -m i386 -k -d "$root/guest/kernel32.def" -l "$B/kernel32.lib"
"${L}llvm-dlltool" -m i386 -k -d "$root/probe/full.def" -l "$B/d3d.lib"
"${L}clang" --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra -Wno-unused-function -I"$root/guest" -I"$B" -c "$root/probe/$1.c" -o "$B/$1.obj"
MSYS_NO_PATHCONV=1 "${L}lld-link" /nodefaultlib /entry:entry /subsystem:console /SAFESEH:NO "$B/$1.obj" "$B/kernel32.lib" "$B/d3d.lib" "/out:$B/$1.exe"
