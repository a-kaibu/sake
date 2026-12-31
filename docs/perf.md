# 性能を数で守る (sake-bench)

時間ではなく、決まった入力から決まる数で性能の退行を止める。偽のホスト (仮想の時計、決まった応答) で動かすので、
同じビルドからは同じ数になる。

```text
cargo build --release --locked -p sake-bench
target/release/sake-bench                       # 測って性能契約を確かめる
target/release/sake-bench --update --table <dir>   # 測った数で表 <dir> を書く (契約が破れていれば書かない)
target/release/sake-bench --table <dir>         # 表 <dir> (変更前を測った数) と照らす。増えた数があれば落ちる
target/release/sake-bench --no-instructions --only <シナリオ>   # Cachegrind なしで一つだけ
target/release/sake-bench --contracts out.jsonl # 全ての契約の診断を JSON の行で書く
```

CI の bench (`sake-ci bench counts`) が動かす。増えた数を拒むことは crates/sake-bench の試験が確かめる。

## 数のゲート (変更前と数え比べる)

表はリポジトリに置かない。PR ごとに書き直す表が、並んだ PR の間の衝突の元だった。bench は PR では走らせず、main の毎時の run が、
前に確かめたコミット (無ければ一つ前) を別の作業木に出し、その木の `sake-bench --update --table` で同じ機械が測った表を作って、
今の main を `--table` で照らす。増えた数があれば落ち、減った数・新しい数・測らなくなった数・生成物の一覧の違いは CI の要約 (`--summary`) に書く。増えるのを認める PR にはラベル `perf-increase` を付ける。
比較範囲がその PR の一つの squash merge だけなら増えた数も要約に書くだけになる。複数の変更をまとめて比べる場合は、別の変更の退行を
隠さないためラベルで許さない。必要なら比較範囲を一つの変更に分けて確かめる。

範囲に複数の変更があるときは、`docs/perf-waivers/<PR 番号など>.tsv` を足して、数ごとに認める幅と理由を書く (一行が `シナリオ<TAB>数の名前<TAB>増え幅<TAB>理由`)。
比べる範囲で足されたファイルだけが効き、同じ数の行は足し合わせる。幅を超えた分と行の無い増加は落ちる。起点が進んだ後のファイルは効かないので消してよい。

表はシナリオごとに一つのファイル (`<dir>/<シナリオ>.tsv`、一行が `数の名前<TAB>値`)。シナリオ (crates/sake-bench/src/scenarios.rs) ごとに、ホストの CPU の命令の数 (Cachegrind、1.05 倍まで)、
確保の回数とバイト数、ホストとの境界の回数と運んだバイト、翻訳の内訳 (訳した・捨てた・置き場を空にした・
最適化した・重複ロードを除いた)、参照実行器へ落ちた理由ごとの回数、段・kome の操作・API・入口ごとの
回数と確保を記録する。命令の数の他は一つでも増えれば落ちる。

### 2026-12-12 の基準更新

[CI #710 の計測](https://github.com/a-kaibu/sake/actions/runs/48943360600/job/150536713701) で 8 件の性能契約が通ったことを確認し、表示された差分を旧値と照合して反映した。命令数の許容幅は 5% のまま。旧基準の `348d45c` 以降、計測対象のゲスト自体に次の変更がある。

| ゲスト | Windows 記録の追加行 | 出力バイト数 | ホストの命令数 |
| --- | ---: | ---: | ---: |
| crt | 101 | 5,493 → 8,819 | 476,402,774 → 643,692,067 |
| gdi | 43 | 3,492 → 4,978 | 71,033,769 → 83,873,754 |

この 2 本で増えた仕事には新しい試験の実行が含まれ、同一負荷での比較には使えない。ほかの 36 シナリオの差は全て確保の減少。標準オブジェクトの登録方法を変えた後の [CI #709](https://github.com/a-kaibu/sake/actions/runs/48942567746) と比べても、組み込み DLL のコピーを省いたことで起動時の確保が各シナリオでさらに 1 回、32,184 バイト減った。

[CI #711 の計測](https://github.com/a-kaibu/sake/actions/runs/48945688136/job/150541121751) では window のキー投函試験を追加した分だけ当該シナリオの記録を更新した。Windows の出力が 6 行、292 バイト増え、API 呼び出しが 546 回から 595 回になった。内訳は投函 3 回、取り出しと空の確認 4 回、出力 42 回。命令数の上限は維持した。

[CI #713 の計測](https://github.com/a-kaibu/sake/actions/runs/48947535197/job/150546990346) では 8 件の契約が通り、変更は crt.optimizing の JIT 呼び出し数と対応する段の回数のみ。緩衝の有無を先に確認すると、このゲストは 22,798 回から 22,824 回に 26 回増える。一方、倉庫番のウィンドウ版 は 1,152,461 回から 1,141,987 回に 10,474 回減った。緩衝済みの流れへの繰り返し出力を優先してこの差を受け入れた。上限や他の数値は変更していない。

記録器で動かした実行からは、体感の指標 (`sake_meter::experience::Experience`、定義はプロファイラーと同じ) の
うち実行ごとに同じ値になるものを `experience.<名前>` の行にする: 見せた画面の数、フレームの間隔・押す入力から
表示まで・音が止まってから鳴るまでの p50/p95/最大 (仮想の時刻、ナノ秒)、応えなかった入力、音の止まり、
資源の量の最大 (`peak.*`) と最初から最後への増え (`growth.*`)。実時間の欄は機械で変わるので載せない。
0 の指標は行にしない (0 から増えれば記録に無い行として落ちる)。

固定費は空のゲスト (`synth::empty`) のシナリオ `empty.baseline`・`empty.optimizing` が守る。実行器を作る
ときの費用 (つなぎの module・遅延したフラグの関数・wasmi の実体) がそのまま命令の数に出る。遅延したフラグの
関数 `flags(op,a,b,prior)` の本体は、ビルドのとき `crates/sake-wasm/build.rs` が実行時と同じ源
(`src/flags.rs`・`src/ops.rs`・`src/divide.rs`) から作って埋め込む (`chain::FLAGS_BODY`)。実行器ごとに
SSA から組み立てていた約 93 万命令が無くなった (つなぎの module は一つ約 1.3 万命令)。埋め込んだ本体が源から
作るものと同じことは試験 `the_built_flags_body_is_what_the_flags_source_makes` が確かめる。

浮動小数点の費用は `floatloop.1x.optimizing`・`floatloop.2x.optimizing` (`synth::float_loop`: x87 の
読み込み・掛け・割り・足し・double の書き込みと読み直しの 7 命令と整数の 3 命令の繰り返し) が守る。2026-12-06 の
時点で x87 の命令は一つずつ参照実行器へ抜けるので、一回の繰り返しが約 4.4 万命令 (整数だけの `ramloop` は約 430)。

SSE の費用は `floatsse.1x.optimizing`・`floatsse.2x.optimizing` (`synth::sse_loop`: floatloop と同じ計算を
CVTSI2SD・MULSD・DIVSD・ADDSD・MOVSD の書き込みと読み直しで行う繰り返しと、SQRTSD・CVTSD2SI) が守る。最適化の段は持ち上げた SSE の命令を状態の記憶の
XMM の欄で読み書きし、MXCSR が既定 (隠しが全て、最も近い値への丸め、FTZ・DAZ なし、PE が立つ) で入力も結果も
例外のフラグを変えない値のときだけ Wasm の f64・f32 で計算する (他は命令の前の状態で参照実行器へ抜ける)。
一回の繰り返しは約 3.5 万命令 (参照実行器へ抜けていた時) から約 7.4 千命令になった。呼び出しの前後に XMM と
MXCSR を写すのは、XMM を触るブロックを読み込んだ後だけ (`abi::Sync`)。SSE を使わない場面の呼び出しの費用は
増やさない。生成物は `codegen.sse-loop`・`codegen.sse-move`。

パックの SSE の費用は `floatpacked.1x.optimizing`・`floatpacked.2x.optimizing` (`synth::packed_loop`: MOVAPS・
DIVPS・MULPS・ADDPS の式と、和への ADDPS、MOVUPS の書き込みと読み直しの繰り返し) が守る。最適化の段はパックの
ADD・SUB・MUL・DIV・SQRT・MIN・MAX (PS・PD) を Wasm の v128 (f32x4・f64x2) で計算し、XMM ごとの v128 の写しを
ブロックの中で持ち続ける (式の途中の結果を XMM の 64 ビットの半分へ戻さない。半分へ書き戻すのは、半分を読む作用の前と
ブロックの出口だけ)。番人は欄ごとの入力と結果の検査を all_true でまとめ、一つでも外れれば命令の前の状態で参照実行器へ
抜ける。MIN・MAX は SSE の向き (等しい・NaN なら二つ目) に合う pmin・pmax の引数を入れ替えた形だけを使い、Wasm の
min・max と relaxed は使わない。一回の繰り返しは約 2.8 万命令 (参照実行器へ抜けていた時) から
約 1.8 千命令になった。wasmi の simd 機能は PIE の起動の再配置 (R_X86_64_RELATIVE) を約 4 千個 (約 5.4 万命令) 増やしたが、
wasmi を使う実行ファイル `sake` (sake-cli。`sake prof` も同じ実行ファイル) と `sake-bench` は Linux の x86-64 では non-PIE で link する
(sake-cli/build/no_pie.rs) ので再配置そのものが無い。これで全ての場面の一度だけの費用が約 31 万命令減った
(`empty.optimizing` 3,724,352 → 3,413,208、simd を入れる前の同じ環境の 3,667,618 より少ない)。生成物は `codegen.sse-packed`。

## 生成した命令の数 (crates/sake-bench/src/codegen.rs)

決まった命令の列 (fixture: 比較と条件分岐、ALU とフラグ、部分幅、読み書き、関数の入口と出口、短いループ、
setcc・cmov、シフト、IMUL、BSF、つなぎ、レジスタへの分岐、SSE の移動と計算) を、実行の統括と同じ道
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

生成物そのもの (SSA の一覧と、筋に `>` を付けた Wasm の一覧) は表と一緒に `<dir>/codegen/<名前>.txt` に書き、
変更前と違えば最初に違う行を要約に書く。前後を読むなら、二つの木で `--update --table` した一覧を diff する。
一つだけ測るなら `sake-bench --no-instructions --only codegen.<名前>`。数えるのは静的な生成物で、
実行したホストの命令の数はシナリオの `instructions` (wasmi を Cachegrind で) と、固定した環境での V8 の
測り方 (docs/measurements.md) で見る。

### 遅延したフラグ (2026-12-06)

最適化の段は、全ての状態フラグを決める ADD・SUB・CMP・AND・OR・XOR・TEST・NEG と、CF を残す INC・DEC の
EFLAGS を作らずに、演算の番号と引数を状態の記憶 (`LAZY_OP`・`LAZY_A`・`LAZY_B`、abi.rs) に置く
(QEMU の cc_op と同じ考え)。Guest SSA の statepoint は `Step::lazy` にその作り方を持ち、`eval` が全ての
差分試験の中で `LazyOp::apply` と statepoint の EFLAGS が等しいことを確かめる。前の EFLAGS は演算の決める
ビットを落とした値にするので、簡約が前の演算のフラグの式を必要なビットだけにする。

- 読む所が作る: Rust の `abi::decode`、baseline の入口 (`chain::materialize`)、最適化の段の入口
  (入口の EFLAGS の要るビットに状態フラグがあるときだけ、`sake_ssa::demand` の需要ビットで決める)。
  作る関数はつなぎの module の `flags(op, a, b, prior)` で、持ち上げと同じ Builder の式
  (`sake_ssa::lazy::materialize`) から、二度使う値だけを局所変数に置いて作る。
- 周を繰り返すブロックは、周の入口の EFLAGS を局所変数に持ち、周の入口で抜けるとき
  (`store_loop_flags`) と、周の入口と状態フラグの外で同じ EFLAGS を書く抜け道で書く。
- EFLAGS の欄を書く関数は、`LAZY_OP` も必ず書く。

効き目 (codegen の筋の命令の数): cmp-jb 160 → 86、ram-loop 249 → 192 (SSA のフラグの値 33 → 3)、
count-loop 161 → 110。wasmi の命令の数: headless.optimizing −30%、crt −16%、ddraw −8.5%、compute −3.6%、ramloop 一周 −29%。
つなぎの module に `flags` を作る費用が実行器ごとに一度 (約 100 万命令) 足される。

### 入口で読むレジスタ (2026-12-06)

最適化の段は、入口の値を使う命令を作りうるレジスタだけを入口で記憶から読む (`Tier::entry_reads`):
値の式・作用・EIP・EFLAGS が使うか、statepoint の欄へ入口と違う値として書くか、周を繰り返して変える
欄。周を繰り返さないブロックでは、記憶のレジスタはどの抜け道でも入口の値なので、入口の値のままの欄は
書かず、変える欄も周の入口で抜けるときは書かない。codegen の筋の命令: cmp-jb 76 → 58、mov-jmp 65 → 44。
wasmi の命令: compute −6.8%、heap −5.0%。試験 `only_the_registers_a_block_uses_are_read_at_entry`。

### 速い経路の表と領域の先頭 (2026-12-06)

最適化の段のブロックは、読み書きが二つ以上か、読み書きのある周を繰り返しうるとき、速い経路の表の先頭
(`TLB_BASE`) と領域の先頭 (`REGION_BASE`) を入口で一度だけ局所変数へ読む (`fast::Bases::Locals`)。
二つの値は呼び出しの初めにホストが書き、呼び出しの中では変わらない。周を繰り返すブロックでは一周ごとの
読み直しが無くなる: wasmi の命令で headless −8.5%、crt −4.3%、compute −3.4%、ramloop 一周 −14%。
二つの読み書きのブロックは静的な命令が 2 増える (入口の 6 と、アクセスごとの −2)。
試験 `the_fast_path_bases_are_read_once_per_block`。表の項目を 12 バイトから 16 バイトにすれば項目の番地の
計算 (掛け算) が一つのシフトと And になるが、表の形は kome の SoftTlb が決めるので kome 側の変更になる。

### 定数で割る DIV・IDIV (2026-12-06)

被除数が 32 ビットに収まる割り算 (符号なしは上位が 0: `xor edx, edx` と 8・16 ビットの形、符号つきは上位が
下位の符号の続き: `cdq` と 8・16 ビットの形) を定数で割るとき、簡約 (`simplify/divide.rs`) が掛け算とシフトに
置き換える。商は掛ける数との上位の積 (`Bin::MulHighU`・`Bin::MulHigh`) をずらした値 (Granlund–Montgomery、
符号つきは Hacker's Delight 10-1)、2 の冪はシフト、余りは `被除数 - 商 × 除数`、溢れの判定は 0 になる。
Wasm の 64 ビットの割り算 (実機の DIV で数十サイクル) が無くなる。CDQ の `0 - ((x >> 31) & 1)` も簡約で
`x` の 31 の算術シフトにする (割り算の形を見分けるため)。0 で割るものと符号つきの -1 (-2^31 / -1 が #DE) は
割り算のまま残る。

z3 のビット列の問いは 64 ビットの割り算と定数の積を比べられない (一つの除数で数分)。定数を掛け・割るだけの式は
整数の線形算術で書けるので、`smt::linear_equivalence` (QF_LIA、値の範囲から回り込みを `ite` で書く) で全ての
被除数について確かめる: 試験 `constant_divisions_become_multiplications` (約 450 の除数、3 秒)、
`constant_divisions_in_optimized_blocks_match_the_reference` (Wasm で参照実行器と比べる)。
数のゲートの行は `codegen.div-const`・`codegen.idiv-const` (と、レジスタで割る `codegen.div-reg`)。

## 一回ごとの確保の回数

数のゲートは変更前より増えた分しか見ないので、前からある確保は素通りする。契約 `allocs-per-iteration`
(crates/sake-bench/src/contracts/allocs.rs) は、繰り返しの場面ごとに「一回の繰り返しで確保する回数」を
`PER_ITERATION` に書いておき、回数を倍にした差がそれと合わなければ落とす。増えれば退行で、減れば書いた数を
下げる。ラベル perf-increase では通らない。よく呼ばれる API は、繰り返しの場面を足してここで縛る。

落ちると、二つの場面を DHAT (`valgrind --tool=dhat`) の下で動かし直し、回数とともに増えた確保の呼び出し元を
多い順に標準エラーへ書く。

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
| api-cost / api-calls | 互換層を通る API (gateloop)、ゲストの中の kernelbase.dll が答える状態を読むだけの API (apiloop) 、競合しないクリティカルセクションの出入り (sectionloop) と空の列を覗く PeekMessageA (peekloop) の一回の呼び出しを、ホストの命令の上限 (`API_CALL_INSTRUCTIONS`) 以内で済ませる |
| api-cost / clock-reads | 互換層を通る API を呼ぶたびにはホストの時計を読まない (gateloop の 128 回の差で一回まで)。V8 では時計を読むたびに JS と Wasm を行き来する |
| reference-cost / instruction-fetch | 参照実行器は命令を読むたびに基準の経路をたどらず、覚えた実行できる頁から読む (compute.reference の一命令あたりのホストの命令を `REFERENCE_STEP_INSTRUCTIONS` 以内) |
| no-leak / api-loops | API の繰り返しを倍にしても、ハンドル・オブジェクト・タイマ・入出力・実体・ゲストのメモリの量の最大 (体感の指標 experience.peak.*) は増えない |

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
