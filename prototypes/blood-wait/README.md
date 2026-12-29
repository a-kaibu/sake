# Blood の試作: kernel32 の待ちと同期

[Blood](https://github.com/anomalyco/blood) (v0.0.26) で、イベント・セマフォ・mutex と
`WaitForSingleObject`・`WaitForMultipleObjects`・`SignalObjectAndWait` の規則を書いた比較用の試作です。
製品のコードではなく、main には入れません。`rust/` は同じ規則の Rust 版です。

## 動かし方

```sh
cd blood && blood test                     # Windows の実測との照合、模型検査、性質の試験
blood build main -o bench && ./bench       # 乱数の呼び出し 1,000 万回
blood build syncw --target wasm32 --emit cdylib -o blood.wasm
cd ../rust && cargo run --release --example run
cargo build --release --target wasm32-unknown-unknown
node ../run.js <wasm>
node ../warm.js <wasm>
```

## 結果 (2026-12-29、4 コアの x86-64 コンテナ)

| | Blood | Rust |
|---|---|---|
| 規則の行数 (空行とコメントを除く) | 280 | 299 |
| 乱数 1,000 万回 (native) | 0.31 秒 | 0.37 秒 |
| 同じ列 (wasm、node 22、2 回目以降) | 0.39 秒 | 0.38 秒 |
| 同じ列 (wasm、node 22、1 回目) | 0.49 秒 | 0.47 秒 |
| wasm の大きさ (gzip) | 6.4 KB | 11.0 KB |
| 全割り込み順の検査 (6 人、418,457 状態) | 1.9 秒 (`verify`) | 2.7 秒 (手書きの幅優先、未調整) |
| 1 式を変えた後の検査 | 0.06 秒 | 0.13 秒 |
| 1 式を変えた後の release ビルド | 0.39 秒 | 0.83 秒 |

- 乱数 1,000 万回の要約値は Blood の native・Blood の wasm・Rust で同じ (13981141623649449992)。
- 検査した状態の数と辺の数は Blood と Rust で同じ (418,457 / 1,863,314)。
- ビルド時間はこの小ささでは差の根拠にならない。大きなコードでの速さは測っていない。

## wasm の速さの差の理由と直し方

対象の並びを毎回ヒープに確保していた最初の版は、wasm で Blood 0.55 秒、Rust 0.42 秒 (2 回目以降)。
確保の回数はどちらも待ち 1 回につき 1 回だが、時間の割合は Blood が約 28%、Rust が約 8% だった。
対象が二つまでならヒープを使わない `Targets` にすると、両方でこの確保が消え、差はほぼ無くなった。

- Blood の wasm (`std.os.target_os() == 3`) は、native にある 15 段の空き塊のキャッシュを通らず、
  毎回 `compiler/llvm/runtime/freestanding.blood` の確保と解放へ行く (`std/rt/buf.blood` の先頭の説明)。
  解放はそのたびに塊の印を確かめる (`__blood_wasm_blk_of`)。
- 要素は Blood が 16 バイト (添字が wasm でも `u64`)、Rust が 8 バイト。
- `Vec.with_capacity` で先に容量を取る、`--lto full` は、測定の揺れを超える差にならなかった。
- それぞれの要因が差の何割かは分けて測っていない。

## Windows の実測との照合

sake の `guest/{waitmany,signalwait,mutex,semaphore,resetevent}.golden` の 161 行と一致する。
比べていないのは 35 行 (スレッドの優先度、作成の結果、終了コード、タイマとコンソールのハンドル)。
場面は `guest/*.c` を手で写したもので、exe をそのまま走らせてはいない。手続き (APC) が呼ばれた印と
`count.total` の数え上げは、試験の側が組み立てる。

## 言語として確かめたこと

- `needs` を書かない関数から時計を呼ぶと、検査が拒む (`service_wiring`)。
- 寿命の注釈なしで、借りている間の変更を拒む (`live_view`)。
- `type Depth = u32 where self >= 1` は、定数の違反は検査で、計算の結果は実行時の trap で止める。
  Flux のような静的な証明ではない。
- 「全て」の待ちを不可分でなくする変異を入れると、模型検査が行き詰まりを見つける。
- 公式の言う所有権検査の穴には、この大きさでは当たらなかった。

Rust 版は sake の今のコード (`sake-kernel32-core` の `wait/`、合図は kome) ではなく、比較のために
Blood 版と一対一で書いたもの。
