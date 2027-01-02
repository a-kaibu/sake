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

## Windows (winapi.c)

CRT もヘッダーも使わない。Windows では x86 の `cl /O2 /GS- winapi.c /link /nodefaultlib /entry:entry /subsystem:console /safeseh:no kernel32.lib user32.lib gdi32.lib`。
できた exe を Windows でそのまま走らせた値と、`sake run` と node/run.mjs で走らせた値を比べる。
TextOut はメモリの DC の初めのフォントで描くので、sake には機械のフォントを渡す (`--fonts`)。

