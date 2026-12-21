#!/usr/bin/env bash
# usage: bash predict/run.sh NAME...  (repository root). Builds guest/NAME.c, runs it, prints a diff against predict/NAME.txt.
set -u
root="$(cd "$(dirname "$0")/.." && pwd)"; work="$root/target/predict"; mkdir -p "$work/run"; cd "$work"
for c in "$HOME/llvm-xz/clang+llvm-20.1.8-x86_64-pc-windows-msvc/bin" "/c/Users/kota/llvm-xz/clang+llvm-20.1.8-x86_64-pc-windows-msvc/bin" "/c/Program Files/LLVM/bin"; do [ -d "$c" ] && PATH="$c:$PATH"; done
for d in "$root"/guest/*.def; do b=$(basename "$d" .def); case $b in dllbase|dllmod|capture*) continue;; esac; llvm-dlltool -m i386 -k -d "$d" -l "$b.lib"; done
export MSYS2_ARG_CONV_EXCL='*'
W() { if command -v cygpath >/dev/null; then cygpath -m "$1"; else echo "$1"; fi; }
for g in "$@"; do
  clang --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -c "$(W "$root/guest/$g.c")" -o $g.obj && lld-link /nologo /machine:x86 /subsystem:console /entry:entry /nodefaultlib /fixed:no /dynamicbase /Brepro /SAFESEH:NO $g.obj *.lib /out:$g.exe || { echo "== $g BUILD FAILED"; continue; }
  (cd run && ../$g.exe > ../$g.out); code=$?
  echo "== $g exit=$code lines=$(wc -l < $g.out) sha256=$(sha256sum < $g.out | cut -c1-64)"
  diff "$root/predict/$g.txt" $g.out && echo "same as prediction"
done
