# プロファイラー (sake-prof)

sake と kome の時間・ゲストの命令・確保を、枠 (段・Win32 API・kome の操作・ゲストの関数) の木に
集めて記録し、表・畳んだ連なり・フレームグラフ・二つの記録の比較で読む。

| 部分 | 場所 | 中身 |
| --- | --- | --- |
| 計測点の型と記録の形式 | `crates/sake-meter` | 枠 (`Frame`)、計測器 (`Meter`、計らない `Off`、集める `Recorder`)、記録 (`Profile`) |
| 計測点 | `crates/sake/src/run.rs`・`run/metered.rs`・`run/io.rs`、`crates/sake-wasm/src/dispatch.rs`・`dispatch/stages.rs` | 実行統括と翻訳の段 |
| ゲストの関数の標本 | `crates/sake/src/run/sample.rs` | スタックの戻り先から呼び出しの連なりを推定する |
| ネイティブのコマンド | `crates/sake-prof` | `run` (wasmi か参照実行器で計測して実行)、`top`・`folded`・`flame`・`diff` |
| V8 の記録 | `node/prof.mjs`、`crates/sake-node/src/exports.rs` (`sake_run_profiled`・`sake_profile`) | Node (V8) で計測して実行し、同じ形式で書く |

kome には手を入れない (依存を持たず `no_std` のまま)。kome の操作の枠は、sake の実行統括が kome を
呼ぶ所に置く。API の処理の中で互換層が呼ぶ kome の操作は、その API の枠に含まれる。

## 使い方

```sh
cargo build --release -p sake-prof
target/release/sake-prof run game.exe -o game.sakeprof            # 計測して実行 (既定は最適化の段まで上げる翻訳を wasmi で)
target/release/sake-prof top game.sakeprof                         # 自分だけの時間の大きい順
target/release/sake-prof top game.sakeprof --by steps --kind ゲスト # ゲストの関数ごとの命令の数
target/release/sake-prof flame game.sakeprof -o game.html          # フレームグラフ (一つの HTML、外の資源を読まない)
target/release/sake-prof folded game.sakeprof > game.folded        # 他のフレームグラフの道具へ
target/release/sake-prof diff before.sakeprof after.sakeprof       # 何が動いたか

cargo build -p sake-node --target wasm32-unknown-unknown --release
node node/prof.mjs target/wasm32-unknown-unknown/release/sake_node.wasm game.exe <記憶域の根> -o v8.sakeprof --fresh-blocks
target/release/sake-prof top v8.sakeprof
```

- `run` の選択肢: `--engine reference|baseline|optimizing`、`--every <命令の数>` (標本の間隔、既定 10000)、
  `--no-guest` (標本を取らない)、`--root <C:\ にするディレクトリ>`、`--steps <上限>`。
  ゲストの標準出力と終了コードは計測しない `sake run` と同じ。終わると上位 25 行を標準エラーへ書く。
- `--by` は `time` (既定)・`steps`・`bytes`・`allocs`・`calls`。`--kind` は `段`・`API`・`kome`・`ゲスト`・`入口`。
- 新しいゲームの読み込みの費用を V8 で測るときは `--fresh-blocks` を付ける。V8 は同じプロセスの中で同じ
  バイト列の module の機械語を使い回す (docs/measurements.md「V8 の初回呼び出しと同じバイト列の使い回し」)。

## 枠

| 印 | 例 | 意味 |
| --- | --- | --- |
| `[段]` | 起動・実行・サービス・例外・待ち・入力・出力・I/Oの終端・後始末・Effectの処理・参照実行器・翻訳(baseline)・持ち上げ(SSA)・簡約・重複ロードの削減・生成(最適化の段)・読み込み(instantiate)・初回呼び出し・つなぎ・置き場を空にする・標本 | 実行統括と翻訳の段 (`sake_meter::Phase`) |
| `[API]` | `kernel32!WriteFile` | 互換層が処理した API と COM の方法 |
| `[入口]` | スレッドの復帰・呼び出しの復帰・音の通知・マルチメディアの時計・DLLの初期化・実装していない関数 | API でない境界の入口 |
| `[kome]` | grant・relinquish・advance・poll_effect・complete・publish_io・release_io | 実行統括が呼ぶ kome の操作 |
| `[ゲスト]` | `game.exe+0x1234`・`foo.dll!Bar`・`頁 game.exe+0x5000` | ゲストの関数 (標本からの推定) |

- 「読み込み(instantiate)」は Wasm の module を作って実体にする時間。V8 では、Node のホストが読み込みの
  直後にブロックを一度呼び (遅延コンパイル)、その時間もここに入る。「初回呼び出し」は統括が module を
  初めて実行する呼び出し。
- 「(枠の外)」はどの枠にも入っていない時間 (記録の根)。

## ゲストの関数の推定

標本の間隔ごとに実行権の予算を区切り、区切りの前にゲストのスタック (ESP から 4 KiB) を読む。
読み込んだイメージの中を指し、その直前の命令が `call` である値を戻り先とみなし、`call` の行き先
(直接の分岐と import の表を通した間接の呼び出し) が内側の関数の入口より前で 1 MiB 以内なら採る。
間接で行き先が読めなければ `?(… から間接)`、一番内側は今の EIP の頁 (`頁 …`) にする。スレッドの
開始関数から戻る入口を見たらそこがスタックの底で、開始関数を一番外の関数にする。API の枠は、
呼び返しの復帰の入口を見た後でだけ採る (古いスタックの値を API と読まない)。

区切っても実行の結果は変わらない (同じ止まり方・命令の数・仮想時刻・ホストから見えた全て)。
`crates/sake/tests/profile.rs` が全ての間隔で確かめる (性質の試験)。

## 記録の形式

```
sake-prof 1
meta unbalanced=<閉じ忘れ> clock_reads=<時計を読んだ回数> read_cost_ns=<一回の費用の見積もり> sampling=<間隔|none>
row <自分の ns> <入った回数> <ゲストの命令> <自分の確保バイト> <自分の確保回数>\t<枠>;<枠>;…
```

- 行は木の節 (根からの枠の名前の連なり)。値は内側の枠を除いた自分の分。全ての行の命令の和は、
  実行した命令の数に等しい。
- `read_cost_ns` は記録を作るときに時計を 64 回読んで見積もる。`top` の注意の行に、計測そのものの費用の
  見積もり (時計を読んだ回数 × 一回の費用) と全体に対する割合を出す。

## 確保の数

`sake-prof run` は大域のアロケータを包み (`crates/sake-prof/src/alloc.rs`、unsafe は
docs/exceptions.toml に載せる)、枠ごとの確保のバイト数と回数を数える。Node の記録は確保を数えない
(Rust 側の確保の経路はネイティブと同じなので、確保はネイティブの記録で読む)。

## 約束 (lint)

- `meter-frames`: 製品のコードは、関数の中で入った枠を同じ関数の中で同じ数だけ閉じる。`Phase::ALL` の段は
  全てどこかで計る。
- `contracts`: `&mut dyn Meter` のような範囲の外の trait の object の上のメソッドは、その引数を変えうると読む。
- 実行器 (`Executor`) は計測器を持つか (`meter`) を必ず答える (既定の実装を持たない。新しい実行器が
  計測器を落とすとコンパイルできない)。
