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
