# usage: build.sh repo outdir names...
R=$1; O=$2; shift 2; mkdir -p $O
export MSYS2_ARG_CONV_EXCL="*"
libs=()
for d in $(cd $R/guest; ls *.def | sed 's/.def//' | grep -v -E '^(plug|dll|capture|sake)'); do llvm-dlltool -m i386 -k -d $R/guest/$d.def -l $O/$d.lib; libs+=($O/$d.lib); done
for g in "$@"; do res=; if [ -f $R/guest/$g.rc ]; then llvm-rc /I $R/guest /FO $O/$g.res $R/guest/$g.rc || exit 1; res=$O/$g.res; fi; clang --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra -Werror -c $R/guest/$g.c -o $O/$g.obj && lld-link /nologo /machine:x86 /subsystem:console /entry:entry /nodefaultlib /fixed:no /dynamicbase /Brepro /out:$O/$g.exe $O/$g.obj $res ${libs[@]} || exit 1; done
