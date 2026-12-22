#!/bin/bash
# buildg.sh out name...
set -e
out=$1; shift; mkdir -p $out
B=${SAKE_LLVM_BIN:-/usr/lib/llvm-18/bin}
libs=()
for d in kernel32 user32 ole32 gdi32 dwrite; do "$B/llvm-dlltool" -m i386 -k -d guest/$d.def -l $out/$d.lib; libs+=($out/$d.lib); done
for n in "$@"; do
"$B/clang" --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra -Werror -c guest/$n.c -o $out/$n.obj
"$B/lld-link" -nologo -machine:x86 -subsystem:console -entry:entry -nodefaultlib -fixed:no -dynamicbase -Brepro -SAFESEH:NO -out:$out/$n.exe $out/$n.obj "${libs[@]}"
done
