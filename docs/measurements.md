# 測った値

測った環境と条件を値と一緒に書く。比べるときは同じ条件で測り直す (B5 で CI が測って閾値と比べる)。

## Node のホスト (B4、2026-11-28)

条件: `node node/run.mjs target/wasm32-unknown-unknown/release/sake_node.wasm headless.exe <dir>`
(`SAKE_METRICS` で JSON を書く)、Node v22.23.5、4 コアの Linux のクラウドの機械、縦断シナリオ
(guest/headless.c、命令 991,658 個)。出力は両方とも guest/headless.golden と同じ。

| 項目 | 翻訳したブロック (V8) | 参照実行器 (Wasm の中) |
|---|---|---|
| sake_node.wasm の読み込み (compile + instantiate) | 10.1 ms | 3.2 ms |
| 実行 | 533 ms | 226 ms |
| ブロックの読み込み (WebAssembly.Module + Instance の合計) | 15.6 ms | — |
| 翻訳したブロック / 捨てたブロック / 残ったブロック | 109 / 26 / 83 | — |
| 生成した Wasm (残ったブロックの合計) | 96,845 バイト | — |
| sake_node.wasm の記憶 | 4,456,448 バイト | 4,259,840 バイト |
| Node の RSS | 61.3 MB | 58.2 MB |

翻訳したブロックの方が遅いのは、演算とメモリの import の一つ一つが JavaScript を通って
sake_node.wasm へ呼び返すため (演算の意味を一つに保つ baseline の形)。呼び返しを減らすのは B5。
捨てたブロック 26 個は、コードと同じ頁のデータへの書き込みによる。

## 受け口の module (B5、2026-11-28)

ブロックの import を受け口の module (crates/sake-wasm/src/adapter.rs) の export にした。受け口は
sake_node.wasm の export を直に呼び、複数の結果は一つの i64 に詰めた答えからほどくので、演算と
1・2・4 バイトのメモリのアクセスは JavaScript を通らない。状態の記憶は 4 バイトずつ写す。
呼び出しの数は変わらない (数は sake_node.wasm が数える)。条件は上と同じ。

| 項目 | 翻訳したブロック (V8) | 参照実行器 (Wasm の中) |
|---|---|---|
| 実行 (node/run.mjs、1 回) | 169 ms (前は 533 ms) | 152 ms |
| 実行 (node/bench.mjs、5 回の中央値) | 139 ms (前は 441 ms) | 136 ms |
| 演算 / メモリ / ブロックの呼び出し | 725,260 / 199,641 / 198,169 | — |
| Node の RSS | 59.4 MB | 56.0 MB |

残りの差はブロックの呼び出し (一つのブロックで平均 5 命令) と、命令ごとのフラグの演算の呼び出しで、
減らすのは段階 8 (E、頻出領域の最適化) の仕事である。
