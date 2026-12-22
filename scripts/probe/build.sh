# 12
# build.sh out name...
set -e
out=$1; shift; mkdir -p "$out"
B=${SAKE_LLVM_BIN:-/usr/lib/llvm-18/bin}
"$B/llvm-dlltool" -m i386 -k -d guest/crt/msvcrt.def -l "$out/msvcrt.lib"
sed -i "/^EXPORTS/a SetProcessAffinityMask@8\nHeapValidate@12\nSetFileApisToOEM@0\nSetFileApisToANSI@0\nDebugBreak@0\nTerminateProcess@8\nDeviceIoControl@32\nMoveFileWithProgressW@20\nGetConsoleMode@8\nSetConsoleMode@8\nGetConsoleScreenBufferInfo@8\nSetConsoleTextAttribute@8\nSetConsoleCursorPosition@8\nWriteConsoleW@20\nWriteConsoleA@20\nReadConsoleW@20\nReadConsoleA@20\nGetNumberOfConsoleInputEvents@8\nFlushConsoleInputBuffer@4\nSetFileTime@16\nSetConsoleCP@4\nSetConsoleOutputCP@4\nGetFileAttributesExA@12" guest/kernel32.def
"$B/llvm-dlltool" -m i386 -k -d guest/kernel32.def -l "$out/kernel32.lib"
for n in "$@"; do
if [ "$n" = crtexcept ]; then sed -i "s/^    out = GetStdHandle(STD_OUTPUT_HANDLE);/&setbuf(stdout, (char *)0);/" guest/crtexcept.c; fi
X=(); if grep -q cxxlink.h "guest/$n.c"; then X=(-x c++ -fexceptions -fcxx-exceptions -fno-threadsafe-statics); fi
if [ "$n" = cxxasync ]; then X+=(-fasync-exceptions); fi
"$B/clang" --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra "${X[@]}" -c "guest/$n.c" -o "$out/$n.obj"
"$B/lld-link" -nologo -machine:x86 -subsystem:$([ "$n" = noconset ] && echo windows || echo console) -entry:entry -nodefaultlib -fixed:no -dynamicbase -Brepro -SAFESEH:NO "-out:$out/$n.exe" "$out/$n.obj" "$out/kernel32.lib" "$out/msvcrt.lib"
done

# 4
"$B/clang" --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -c guest/dllbase.c -o "$out/dllbase.obj"
"$B/lld-link" -nologo -machine:x86 -dll -entry:DllMain -nodefaultlib -dynamicbase -Brepro -SAFESEH:NO -def:guest/dllbase.def "-out:$out/dllbase.dll" "$out/dllbase.obj" "$out/kernel32.lib"
