# 本物と比べた速さ

測った値は docs/measurements.md「本物と比べた速さ」。同じ実行ファイルを本物の OS と sake で走らせ、1 回の時間の比を見る。CI では走らせない (時間は機械で変わる)。
どちらも自分で時間を測り、0.5 秒以上になる回数を探してから 5 回測って「名前 中央値 最小 最大 (ナノ秒)」を書く。

## Linux (kernels.c)

```sh
gcc -m32 -O2 -static -o kernels32 kernels.c     # 64 ビットは -m64
./kernels32                                       # 本物
sake linux --steps 1000000000000 ./kernels32      # 手元の解釈実行
node node/run.mjs <sake_node.wasm> ./kernels32 . --steps 1000000000000 --linux   # 翻訳実行 (Node)
node crates/sake-bench/speed/chrome.mjs <sake_node.wasm> ./kernels32            # 翻訳実行 (Chrome の Worker)
```

## Windows の exe にした kernels.c

Linux 版と同じ項目を、sake の msvcrt.dll と kernel32 を呼ぶ 32 ビットの exe で測る。CRT のヘッダーは使わない。llvm-mingw の道具で作る:

```sh
llvm-dlltool -m i386 -k -d msvcrt.def -l libmsvcrt.a
llvm-dlltool -m i386 -k -d kernel32.def -l libk32.a
i686-w64-mingw32-clang -O2 -fno-builtin -nostdlib -Wl,--entry=_entry -Wl,--subsystem,console -o kernels32.exe kernels.c libmsvcrt.a libk32.a -lclang_rt.builtins-i386
node node/run.mjs <sake_node.wasm> kernels32.exe . --steps 10000000000000 -- <項目>   # 項目の名前は kernels.c
```

## Windows (winapi.c)

CRT もヘッダーも使わない。Windows では x86 の `cl /O2 /GS- winapi.c /link /nodefaultlib /entry:entry /subsystem:console /safeseh:no kernel32.lib user32.lib gdi32.lib`。
できた exe を Windows でそのまま走らせた値と、`sake run` と node/run.mjs で走らせた値を比べる。
TextOut はメモリの DC の初めのフォントで描くので、sake には機械のフォントを渡す (`--fonts`)。

