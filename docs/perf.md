# 性能を数で守る (sake-bench)

時間ではなく、決まった入力から決まる数で性能の退行を止める。偽のホスト (仮想の時計、決まった応答) で動かすので、
同じビルドからは同じ数になる。

```text
cargo build --release --locked -p sake-bench
target/release/sake-bench                       # 測って docs/perf-counts.tsv と照らし、性能契約を確かめる
target/release/sake-bench --update              # 測った数で表を書き直す (契約が破れていれば書き直さない)
target/release/sake-bench --no-instructions --only <シナリオ>   # Cachegrind なしで一つだけ
target/release/sake-bench --contracts out.jsonl # 全ての契約の診断を JSON の行で書く
```

CI の bench (scripts/ci/bench.sh) が動かし、表をわざと壊した写しで落ちることも確かめる。

## 数のゲート (docs/perf-counts.tsv)

シナリオ (crates/sake-bench/src/scenarios.rs) ごとに、ホストの CPU の命令の数 (Cachegrind、1.05 倍まで)、
確保の回数とバイト数、ホストとの境界の回数と運んだバイト、翻訳の内訳 (訳した・捨てた・置き場を空にした・
最適化した・重複ロードを除いた)、参照実行器へ落ちた理由ごとの回数、段・kome の操作・API・入口ごとの
回数と確保を記録する。命令の数の他は一致しなければ落ちる (減っても落ちるので、良くなったら `--update`)。

## 生成した命令の数 (crates/sake-bench/src/codegen.rs)

決まった命令の列 (fixture: 比較と条件分岐、ALU とフラグ、部分幅、読み書き、関数の入口と出口、短いループ、
setcc・cmov、シフト、IMUL、BSF、つなぎ、レジスタへの分岐) を、実行の統括と同じ道
(`sake_wasm::tier::prepare` → `tier::module`) で Guest SSA と最適化の段の Wasm にし、中身を種類ごとに数えて
表の `codegen.<名前>` の行に記録する。他の数と同じく一致しなければ落ちる。数え方は crates/sake-census (プロファイラーも熱いブロックに使う)。

| 数 | 中身 |
| --- | --- |
| `ssa.main` | 本筋で計算する演算 (作用と最後の statepoint から辿れる、定数と入口でない値) |
| `ssa.flags` | そのうち最後の EFLAGS からだけ辿れる演算 (フラグを作るだけの仕事) |
| `ssa.exits` | 途中の出口でだけ計算する演算 |
| `ssa.effects` | メモリの作用 |
| `wasm.<種類>` / `path.<種類>` | Wasm の関数の全ての命令 / 抜け道を通らない筋 (出口の if に入らず、速い経路が当たり、周を繰り返さずに最後の出口で抜ける一回) の命令。種類は state (レジスタ・EIP・EFLAGS の欄の読み書き)・abi (状態の記憶の他の欄)・guest (速い経路の表とゲストのメモリ)・helper (import の呼び出し)・chain (つなぎ)・local・const・control・alu・other (作らないはずの命令、試験が 0 を確かめる) |
| `wasm.total` / `path.total` / `wasm.bytes` | 合計と関数の本体のバイト数 |

生成物そのもの (SSA の一覧と、筋に `>` を付けた Wasm の一覧) は docs/codegen/<名前>.txt に記録し、
一文字でも違えば落ちる。`--update` が書き直すので、変更の前後は `git diff docs/codegen` で読める。
一つだけ測るなら `sake-bench --no-instructions --only codegen.<名前>`。数えるのは静的な生成物で、
実行したホストの命令の数はシナリオの `instructions` (wasmi を Cachegrind で) と、固定した環境での V8 の
測り方 (docs/measurements.md) で見る。

## 性能契約 (crates/sake-bench/src/contracts.rs)

数のゲートは記録からの変化を見つけるが、記録し直せば退行も通る。契約は記録し直しても変わらない約束で、
`--update` も契約が破れていれば表を書き直さない。一回ごとの費用は、回数だけ違う二つのシナリオ
(crates/sake-bench/src/synth.rs、`*.1x.*` と `*.2x.*`) の差で測る。起動・翻訳・後始末の費用は両方で同じ
なので消える。

| 規則 / 場面 | 約束 |
| --- | --- |
| steady-state / ram-loop.baseline, ram-loop.optimizing | 訳し終えた RAM の読み書きの繰り返しは、一回ごとに確保・翻訳・参照実行器・ホストの呼び出し・ブロックの呼び出しを増やさない |
| steady-state / state-api-loop | 状態を読むだけの API の呼び出しは一回ごとに確保せず、訳し直さない |
| retranslate-only-when-needed / virtual-alloc-loop | 頁の確保と解放で対応が変わっても、コードの頁が変わらなければ訳し直さない |
| retranslate-only-when-needed / file-write-loop | 作って書いて閉じる繰り返しは訳し直さず、書いたバイトだけをホストへ運ぶ |
| copy-once / partial-write | 大きな書き込みをホストが 4 KiB ずつ終えても、増える確保は書き込みの大きさまで |
| pass-once / optimizing-scenarios | 簡約は持ち上げごとに一度、読み出しを除いたブロックだけもう一度。重複ロードの削減は持ち上げごとに一度 |

破れた契約は、標準出力へ一行の JSON の診断を書く:

```json
{"rule":"steady-state","case":"state-api-loop","result":"contract_violation","about":"…",
 "observed":{"allocs (一回ごとの差)":128},"expected":{"allocs (一回ごとの差)":"== 0"},
 "evidence":{"scenarios":["apiloop.1x.optimizing","apiloop.2x.optimizing"],"reproduce":"target/release/sake-bench --no-instructions --only apiloop.1x.optimizing && …"}}
```

契約ごとに、守っている表を破れた形に変える壊し方 (`breaks`) を持ち、試験
`every_contract_detects_each_of_its_breakages` が全ての壊し方を検出することを確かめる。実装を壊して確かめた例
(2026-12-06): 頁の世代をアドレス空間の世代に戻すと virtual-alloc-loop が、つなぎの並びを実行ごとに作り直すと
state-api-loop が落ちる。計測器の枠の外で簡約を二度掛けると、契約ではなく数のゲート (確保の数) が落ちる。

## 書いた形で守る規則 (sake-lint)

数で守れない形 (作ってはならない型、熱い経路での確保や dyn) は sake-lint が確かめる: hot-path
(docs/hot-paths.toml)、translator-cost (命令の値の列・簡約の木の表・命令ごとの実行量の抜け道・ブロックごとの
module の頭)。特定の行の書き方を固定する規則は、数のゲートと契約へ置き換えていく (レビュー ada52fb7 §4)。
