set -e
export MSYS_NO_PATHCONV=1
out=target/probe; mkdir -p $out
C="clang --target=i686-pc-windows-msvc -march=i686 -mno-sse -Os -ffreestanding -fno-builtin -fno-stack-protector -mno-stack-arg-probe -Wall -Wextra -Werror -c"
for d in kernel32 d3d12; do llvm-dlltool -m i386 -k -d guest/$d.def -l $out/$d.lib; done
for g in d3d12root d3d12dev d3d12back; do $C guest/$g.c -o $out/$g.obj; lld-link -nologo -machine:x86 -subsystem:console -entry:entry -nodefaultlib -fixed:no -dynamicbase -Brepro $([ $g = d3d12back ] && echo -safeseh:no) -out:$out/$g.exe $out/$g.obj $out/kernel32.lib $out/d3d12.lib; done
for g in d3d12root d3d12dev d3d12back; do
  code=0; $out/$g.exe > $out/$g.txt || code=$?
  echo "exit $g $code"; wc $out/$g.txt
done
