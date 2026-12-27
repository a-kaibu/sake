#!/usr/bin/env bash
set -e
root=$(cd "$(dirname "$0")/.." && pwd); B=$2; mkdir -p "$B"; src=$root/probe/$1.c; def=$root/probe/full.def; if [ -f "$root/guest/$1.c" ]; then src=$root/guest/$1.c; def=$root/guest/d3dcompiler_47.def; fi; L="${SAKE_LLVM_BIN:+$SAKE_LLVM_BIN/}"
"${L}llvm-dlltool" -m i386 -k -d "$root/probe/k.def" -l "$B/kernel32.lib"
"${L}llvm-dlltool" -m i386 -k -d "$def" -l "$B/d3d.lib"
"${L}clang" --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra -Werror -Wno-unused -I"$root/guest" -I"$B" -c "$src" -o "$B/$1.obj"
"${L}llvm-dlltool" -m i386 -k -d "$root/probe/psapi.def" -l "$B/psapi.lib"
for d in d3d11 dxgi user32 d3d10 d3d10_1; do "${L}llvm-dlltool" -m i386 -k -d "$root/guest/$d.def" -l "$B/$d.lib"; done
MSYS_NO_PATHCONV=1 "${L}lld-link" /nodefaultlib /entry:entry /subsystem:console /SAFESEH:NO "$B/$1.obj" "$B/kernel32.lib" "$B/d3d.lib" "$B/psapi.lib" "$B/d3d11.lib" "$B/dxgi.lib" "$B/user32.lib" "$B/d3d10.lib" "$B/d3d10_1.lib" "/out:$B/$1.exe"
