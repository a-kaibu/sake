# SSA→Wasm 翻訳と V8 読み込みの実測

測定日: 2026-11-29。比較元は [main `ffabb7d`](https://github.com/a-kaibu/sake/commit/ffabb7d7652b881578089c29e63b58207c5bc7cf)。測定した修正版は [`89c2daa`](https://github.com/a-kaibu/sake/commit/89c2daad6aa071daf97246e04b3ae956a60eee51)。公開した修正版の tree と測定時の tree が一致することを確認した。 バイナリ・入力・計測器の SHA-256 はデータファイルに記録している。

## 1割の判定に使う範囲

SSA→Wasm 翻訳は、ゲスト命令の持ち上げ、簡約、重複ロードの削減、ヘッダーと本体の生成を合わせた処理である。V8 読み込み callback は、生成した Module／Instance の作成とブロック接続・切断の JavaScript callback である。CPU profiler で `sake_run` の呼び出し中のサンプルを抽出し、その時間の合計に対して両方がそれぞれ10%以下になるかを評価した。

同じプロセスで直後に再実行する場合と、新しいプロセスの初回を分けた。初回には、関数を初めて呼ぶ時点で行う V8 の遅延コンパイルがある。constructor のタイマではこの費用を拾えないため、別途 V8 trace で記録した。

修正版の再実行時の四指標は、今回の測定ではそれぞれ10%以下だった。 **初回の遅延コンパイルまで含む条件は未達**である。 継続実行での測定値を、初回起動にも適用することはできない。割合の条件を満たすことは、比較元より全ての指標が改善したことを意味しない。

## 比較元に既に含まれていた改善

比較元には、ループの入口で実行量を確認する `Code::Short`、頻出命令の直接符号化、読み出しが減らなかった場合の二度目の簡約の省略が既に含まれる。module ヘッダーも baseline 用と最適化段用の二種類を一度作って再利用し、最適化段では演算・メモリの helper の import を load/store に絞っている。状態・ゲストのメモリとつなぎの関数は引き続き import する。

一度だけ使う中間値を式のまま書く処理、最適化段で本筋の値を決まる時点の順に一度ずつ調べる処理、頁の実体・位置・権限による対応の識別も、比較元に含まれる。同時期の x87・デコーダー・参照実行器・CRT の修正を含め、両版で同じ main の実装を使う。これらの改善分を今回の追加差分へ帰属させない。

今回の追加差分は、SSA の探索と複製の削減、Node の追加コピーと計測値の修正、それらを比較する計測スクリプトと native benchmark である。Wasm 本体、二種類のヘッダー、最適化段の生成順、頁の識別は main の実装を保持した。

## 再実行時の割合

各版・各ゲストにつき一つのプロセスで90回実行し、初回を除く89回のサンプルの `timeDeltas` を合計した。間隔は100 µs。89個の独立したプロセスを測った値ではなく、サンプリングによる推定であり、個々の実行に対する上限保証ではない。

| ゲスト | 処理 | 比較元 | 修正版 | 10%以下の判定 |
|---|---|---:|---:|---|
| compute | SSA→Wasm 翻訳 | 9.83% | 9.11% | 達成 |
| compute | V8 読み込み callback | 9.32% | 8.79% | 達成 |
| headless | SSA→Wasm 翻訳 | 4.68% | 4.78% | 達成 |
| headless | V8 読み込み callback | 3.76% | 3.72% | 達成 |

export を呼ぶ専用関数をスタックに持つサンプルだけを数え、profiler の開始・停止、入力コピー、結果の整形を分母へ入れない。ヘッダー生成も翻訳へ含める。読み込み callback の外側の遅延コンパイルと背景スレッドは、この表の loader 値には含まれない。プロファイル自体が実行やコンパイルへ影響するため、経過時間は別の計測で比較した。

## 経過時間と生成量

CPU profiler を外し、constructor と callback の外側に同じタイマを付けて両版を交互の順で動かした。各版・各ゲストで新しいプロセスを9個作り、各プロセスで4回実行した。下表は2〜4回目、計27観測の中央値である。

| ゲスト | 測定対象 | 比較元 | 修正版 | 短縮率 |
|---|---|---:|---:|---:|
| compute | sake_run の経過時間 | 20.420 ms | 19.968 ms | 2.2% |
| compute | 生成ブロックの読み込み | 1.480 ms | 1.334 ms | 9.9% |
| headless | sake_run の経過時間 | 19.027 ms | 20.039 ms | -5.3% |
| headless | 生成ブロックの読み込み | 0.550 ms | 0.587 ms | -6.7% |

headless の総実行時間（`sake_run` の経過時間）の中央値は 19.026566 → 20.039381 ms と 5.3%増えており、headless 全体の高速化は確認できなかった。

`sake_run` の経過時間に runtime の load、入力コピー、結果の整形は含めない。生成ブロックの読み込みは Module／Instance を作る callback の範囲であり、ブロック接続 callback は別の値としてデータへ保存した。各列の中央値は独立に求めるため、時間の中央値同士を割って、割合の中央値を再現することはできない。

| ゲスト | 比較元の生成 bytes | 修正版の生成 bytes | 削減率 | module数: 比較元 → 修正版 |
|---|---:|---:|---:|---:|
| compute | 55,971 | 55,971 | 0.0% | 52 → 52 |
| headless | 22,550 | 22,550 | 0.0% | 16 → 16 |

生成量は一回の実行中に作った全 module の Wasm bytes の合計で、V8 の機械語の使用量や RSS ではない。ゲスト命令数は両版で compute 2,664,012、headless 992,726 と一致し、全ての Node 計測で終了コード42、golden 出力との byte 一致、終了後の生存ブロック数0を確認した。

## 初回に残る遅延コンパイル

各版・各ゲストで新しいプロセスを3個作り、V8 trace の主スレッドの compile・instantiate・lazy compile を記録した。入れ子の時間区間は和集合で数える。`CompileLazy` イベントには module の識別情報がないため、sake 本体、adapter、生成ブロックへの完全な分解はしていない。

| ゲスト | 版 | 初回run内の割合 | 遅延コンパイル | load＋初回run内の割合 |
|---|---|---:|---:|---:|
| compute | baseline | 41.87% | 17.183 ms | 38.76% |
| compute | candidate | 40.56% | 14.631 ms | 39.44% |
| headless | baseline | 43.09% | 17.364 ms | 41.82% |
| headless | candidate | 41.79% | 14.352 ms | 38.87% |

最後の列は各プロセスの load と初回runの blocking 時間を加え、二つの区間の経過時間の合計で割った後、3標本の中央値を取った。分子は主スレッドの compile・instantiate・lazy compile イベントの区間の和集合で、Table.set や JavaScript の管理処理は含めない。分母は load と初回runの経過時間なので、その区間内の管理処理も含む。load 終了から run 開始までの入力準備は、どちらにも含めない。

背景の最適化コンパイルは別項目へ記録した。その値は worker スレッドの `TopTierCompilation` の区間の和集合で、CPU 時間の総和ではない。少数標本の数ポイントの差から改善・退行を断定せず、初回の主スレッドの費用が10%を超えるかを判定する。

起動前の warm-up は初回費用を別の時点で支払う方法なので、その時間を消えた費用として扱わない。初回費用を減らす設計を検討する際は、遅延コンパイルを本体と生成ブロックへ分解し、初回にコンパイルする量やコンパイルと実行の進め方を評価する必要がある。

## 追加したコードの変更

SSA の共有表では、既存値の有無を調べたときに空き欄も求め、挿入時に同じハッシュと衝突探索を繰り返さない。表が成長した場合だけ位置を破棄して再探索する。共有しない Load 値は検索せず追加する。比較元の表の容量予約とハッシュ関数は保持した。

SSA の不要値を削除する処理は、fold が所有する配列を詰め、作用と statepoint の参照番号もその場で置き換える。重複ロードを除かない場合は元の Block を使い続け、新しい Block の複製を作らない。二度目の簡約を条件付きで行う既存の判断は保持した。

Node の同期 Module constructor の直前にあった追加コピーを除いた。計測値と callback 回数も毎回リセットし、一回分の時間と累積値が混ざらないようにした。細かい接続タイマは profile を有効にした場合だけ動かす。比較には、旧ホストにも同じ形で付ける外付け計器を使用した。

計測後、性能ゲートが失敗理由を出力してから終了しない場合を確認したため、ゲート末尾の `process.exit(1)` を `process.exitCode = 1` に変更した。判定条件と失敗時の終了コードは保持し、成功表示は成功時だけ出す。通常の性能ゲートと4種類の退行の拒否を、この変更後に通している。runtimeと計測器の実装は測定時から変えていない。

## 合成入力による工程別の診断

64命令の入力で、持ち上げから Wasm 生成までの通し時間を native 上で測った。V8、ゲスト実行、ヘッダーの初回生成はこの表に含まれない。

| 入力（64命令） | 通し時間: 比較元 → 修正版 | 旧時間に対する割合 | Wasm bytes: 比較元 → 修正版 |
|---|---:|---:|---:|
| レジスタ加算 | 207.9 → 203.8 µs | 98.0% | 9,814 → 9,814 |
| メモリを読み出して加算 | 307.3 → 346.9 µs | 112.9% | 9,952 → 9,952 |
| メモリへの加算・書き戻し | 4,723.9 → 4,938.8 µs | 104.5% | 647,880 → 647,880 |
| 同じメモリの反復読み出し | 26.5 → 22.4 µs | 84.6% | 499 → 499 |

両版で同じ benchmark と `--pipeline=changed` を使い、Head を再利用した。比較元でも既に不要な二度目の簡約を省くため、比較元だけ毎回二度簡約する条件にはしていない。200回の準備実行後、50回ずつまとめて300 ms以上測った平均で、生成物の解放も含む。

4・16・64命令の全12入力と工程別の値はデータファイルにある。工程別の測定は独立なので、列を加えて通し時間とはしない。両版の公開 dedupe API を使うため、本番の修正版だけが省く無変更時の複製は、この診断では両版に含まれる。実ゲーム全体の短縮率として扱う表でもない。

## 検証と環境

全254テストがスキップなしで通過し、実行は30秒で既存の60秒の予算内だった。SSA の Z3 同値検査、参照実行器と Wasm の差分、Budget／Fault／自己書き換え、Node の golden を含む。今回の追加試験では、共有表で衝突と成長が続いても既存値を保持することを確認した。無変更を通知する重複ロード削減 API の結果と、同じ Sake を再実行しても呼び出し・module・接続回数が累積しないことも検証した。

workspace全targetとwasm32のClippy、独自lintの62規則が通過した。性能ゲートの時間許容値、速度比の下限、メモリ上限は維持し、呼び返し数・速度比・生成量・メモリ予算を意図的に壊した4種類の写しを全て拒否した。lintの二度目の簡約に関する制約は新APIへ合わせ、無変更時の複製を戻す変更も検出する自己試験を追加した。

環境は Node v24.22.3 / V8 13.6.233.17-node.63、Linux x86_64、AMD EPYC 9V74、Rust 1.100.0、Clang 18.1.8、Z3 5.4.1。ゲストのコンパイラはCIに合わせてLLVM18へ固定し、通常releaseで測った。LTOやcodegen-unitsの追加指定は使っていない。共有ホストの値で、別のゲームや機械の割合の保証には使わない。

## 研究・事例を使った判断

[V8 の Turboshaft 移行報告（2025-03-25）](https://v8.dev/blog/leaving-the-sea-of-nodes)は、訪問順序が決まりにくいグラフで再訪や状態管理が増え、局所性も悪くなる問題を説明する。今回の SSA は既存の番号順の配列を保ち、探索結果の再利用と配列の in-place な圧縮へ適用範囲を絞った。別の IR への移行は行っていない。

[W3C WebAssembly JavaScript Interface（2026-11-24 CR Draft）](https://www.w3.org/TR/2026/CRD-wasm-js-api-2-20261124/#dom-module-module)は、Module constructor が入力 bytes のコピーを `stableBytes` として使う手順を定める。sake の同期 import が戻るまで Rust は進まず、入力メモリは非共有なので、constructor 直前の slice を省いて元の view を渡せる。省いたのは呼び出し側の追加コピーである。

[v86 の公式設計資料](https://github.com/copy/v86/blob/master/docs/how-it-works.md)は module の生成費用と、複数ページをまとめる翻訳方式、大きな関数や locals によるメモリ負担を説明する。sake でも import 数とヘッダー生成を減らす方向を検討したが、最終比較では main に既にある二種類のヘッダーと、最適化段の helper を load/store に絞る方式を採用した。これによる性能寄与は比較元にも含まれ、今回の追加差分による短縮としては数えない。複数ブロックの集約は、書き換え後の無効化と保持期間も変えるため、この差分には含めていない。

[V8 の Wasm アーキテクチャ資料](https://github.com/v8/v8/blob/main/docs/wasm/architecture.md)では、初回呼び出し時の Liftoff と、その後の最適化を区別している。constructor の時間だけを V8 の全費用とせず、今回も lazy compile と背景の最適化を別に記録した。

[TrueJIT（MPLR 2026、著者の公開概要）](https://tom-spink.com/publications/2026-truejit/)と[公開実装](https://github.com/khordadi/truejit)は、中央コンパイラの共有キャッシュ、要求順序の予測、ネイティブコードの先行配信で待ち時間を減らす研究である。sake の Node ホストへ採るにはコードの受け渡しとクライアントの構成も変わるため、今回の局所修正へは採らず、初回費用を減らす設計候補として扱った。論文の改善率を今回の測定値へ当てはめていない。

## 再現手順

Rust 1.100.0、Node v24.22.3、LLVM18を使用する。以下は修正版のcheckoutで実行する。CPU／traceでは両版のhostを明示し、計測中にビルドや別の性能試験を並行させない。

```sh
export SAKE_LLVM_BIN=/usr/lib/llvm-18/bin
git worktree add ../sake-before ffabb7d7652b881578089c29e63b58207c5bc7cf
CARGO_TARGET_DIR="$PWD/target-before" cargo build --manifest-path ../sake-before/Cargo.toml -p sake-node --target wasm32-unknown-unknown --release --locked
cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
cargo run -q --locked -p sake-testkit --bin sake-guest -- target/perf/guest
OLD_WASM="$PWD/target-before/wasm32-unknown-unknown/release/sake_node.wasm"
NEW_WASM="$PWD/target/wasm32-unknown-unknown/release/sake_node.wasm"
OLD_HOST="$PWD/../sake-before/node/sake.mjs"
GUESTS="$PWD/target/perf/guest"
node node/profile-load.mjs "$OLD_WASM" "$GUESTS" --host "$OLD_HOST" --compare "$NEW_WASM" --compare-host node/sake.mjs --samples 9 --runs 4 --out target/perf/load.json
node node/profile-cpu.mjs "$OLD_WASM" "$GUESTS" compute target/perf/cpu-before --host "$OLD_HOST" --runs 90
node node/profile-cpu.mjs "$NEW_WASM" "$GUESTS" compute target/perf/cpu-after --runs 90
node node/profile-trace.mjs "$OLD_WASM" "$GUESTS" --host "$OLD_HOST" --scenario compute --runs 4 --out target/perf/trace-before.json
node node/profile-trace.mjs "$NEW_WASM" "$GUESTS" --scenario compute --runs 4 --out target/perf/trace-after.json
cargo bench -p sake-wasm --bench translation --locked -- --pipeline=changed --millis=300
```

CPU／traceはheadlessでも繰り返し、traceは各版・各ゲストで新しいプロセスを3回作る。nativeの比較元へ同じbenchmarkとbench宣言をコピーする手順は benchmark 冒頭にある。検証は `scripts/ci/test.sh`、workspace／wasm32のClippy、`cargo run -p sake-lint`、`scripts/ci/bench.sh` を使う。

集計値、各実行の観測、traceの各標本、環境、検証、SHA-256は [ssa-v8-performance-data.json](ssa-v8-performance-data.json) にある。
