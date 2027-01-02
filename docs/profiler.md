# プロファイラー (sake-prof)

実際のゲームを遊んだときの性能と互換性を一つの記録で読む。sake と kome の時間・ゲストの命令・確保を
枠 (段・参照実行・Win32 API・kome の操作・ゲストの関数) の木に集め、同じ記録に出来事の時系列 (画面・
入力・音の止まり・資源の量・API の引数と戻り値・停止)、熱いブロック、翻訳の数、実装していない import を
持つ。表・畳んだ連なり・フレームグラフ・一目で読む HTML のレポート・機械で読む要約・二つの記録の比較で読む。

| 部分 | 場所 | 中身 |
| --- | --- | --- |
| 計測点の型と記録の形式 | `crates/sake-meter` | 枠 (`Frame`)、出来事 (`event::Event`・`Mark`)、ブロック (`jit::BlockRun`)、引数の型 (`capture`)、計測器 (`Meter`、計らない `Off`、集める `Recorder`)、記録 (`Profile`)、体感の指標 (`experience::Experience`) |
| 計測点 | `crates/sake/src/run.rs`・`run/metered.rs`・`run/observe.rs`・`run/io.rs`、`crates/sake-wasm/src/dispatch.rs`・`dispatch/stages.rs` | 実行統括と翻訳の段、出来事、ブロックの返り方 |
| ゲストの関数の標本 | `crates/sake/src/run/sample.rs` | スタックの戻り先から呼び出しの連なりを推定する |
| ネイティブのコマンド | `crates/sake-prof` | `run`・`replay`・`top`・`folded`・`flame`・`report`・`summary`・`diff`・`fetch` |
| V8 の記録 | `node/prof.mjs`、`crates/sake-node/src/exports.rs` (`sake_capture`) と `exports/measured.rs` (`sake_run_profiled`・`sake_profile`) | Node (V8) で計測して実行し、同じ形式で書く |

kome には手を入れない (依存を持たず `no_std` のまま)。kome の操作の枠と資源の数 (`Kernel::census`) は、
sake の実行統括が kome を呼ぶ所で取る。

計測しない実行の費用は 0。実行器の定数 `Executor::METERED` が偽 (`Reference`・`Translator`) なら、観測の
関数 (`run/observe.rs`) は最初の文で戻り、出来事を作らない (定数なので最適化で消える)。観測の関数を足すときも
最初の文をこれにする。

## 使い方

読むのは AI。`run` と `replay` は終わると `triage` の JSON を一行で標準エラーへ書く。まずそれを読み、
細かく見るときに `top`・`summary`・`diff` を使う。`report`・`flame` (HTML) は人が目で見るときだけ。

```sh
cargo build --release -p sake-cli
P="target/release/sake prof"   # 以下 $P は引用符で囲まない
$P fetch 体験版の名前 --list                       # VN Mirror Archive の目録から探す
$P fetch 973a889120be                               # SHA-256 の頭で一つに絞って落とし、確かめて展開 (場所と実行ファイルを出す)
$P run game.exe -o game.sakeprof --codepage 932 --args 'kernel32!Create*,user32!*' --record game.trace
$P triage game.sakeprof                             # AI が読む JSON (止まった所・次に実装する API・遅い所)
$P report game.sakeprof                             # game.report.html (人が目で見るとき)
$P summary game.sakeprof                            # `名前 値` の行 (性能のゲートが読む)
$P top game.sakeprof --kind 参照実行                # 参照実行器へ落ちた理由ごとの時間
$P replay game.exe game.trace -o after.sakeprof     # 同じ入力で計測し直す (コードを変えた後)
$P diff game.sakeprof after.sakeprof                # 数の違いと枠ごとの違い
$P flame game.sakeprof -o game.html                 # フレームグラフ

cargo build -p sake-node --target wasm32-unknown-unknown --release
node node/prof.mjs target/wasm32-unknown-unknown/release/sake_node.wasm game.exe <記憶域の根> -o v8.sakeprof --args 'kernel32!*'
$P report v8.sakeprof
```

`node/prof.mjs` も `--record <sake の記録>` で録りながら計測し、`--replay <sake の記録>` で記録を再生しながら計測する
(記録と違えば終了コード 3。`sake record` や `--reference` の記録を翻訳の実行器で再生するのは `--cross`)。`--input <入力の台本>` と `--virtual-clock` もネイティブと同じで、`--record` と一緒に使える。`--baseline` はネイティブの `--engine baseline` と同じ段の翻訳で動かす。

- `run` の選択肢: `--engine reference|baseline|optimizing`、`--every <命令の数>` (標本の間隔、既定 10000)、
  `--no-guest` (標本を取らない)、`--args <型,…>` (`モジュール!名前`、`*` は何にでも合う。大小を区別しない)、
  `--args-limit <回数>` (一つの API ごと、既定 16)、`--root <C:\ にするディレクトリ>`、`--steps <上限>`、
  `--codepage 932|1252`、`--screen 1024x768|800x600|1280x720`、`--bench` (ベンチの台本に答える。台本の終わりは終了コード 0)、`--input <入力の台本>` (sake の記録の
  `input <ナノ秒> <入力>` の行を並べたテキスト。`#` の行は読まない。書いた時刻に届く)、`--scenes <場面の台本> --shots <ディレクトリ>`
  (記録した画面に着くまで動かして止まり、報告 report.txt と着いた画面を置く。台本は `sake-trials stages <sha>` が
  作る。台本の終わりは終了コード 0)、`--record <sake の記録>`
  (ホストとのやり取りを sake-trace に書く)、`--virtual-clock` (時計を実時間でなく命令の数と眠りだけで進める。1 命令
  10 ナノ秒、互換層がゲストの代わりに写した画素一つが 1 ナノ秒、壁時計は 2026-01-01 から。同じ実行は毎回同じ数になり、実ゲームの継続ベンチ (crates/sake-trials) が使う)。
  ゲストの標準出力と終了コードは計測しない `sake run` と同じ。標本は同じスレッドが `--every` 命令を実行するたびに
  取り直し、短い実行が続いても間隔を守る。起動 (イメージと DLL を結ぶ) で止まった実行も終わり方が記録に残る。
- `replay` は sake の記録を再生しながら計測する。記録は実行器を照らすので、記録したときと同じ `--engine` で。
  記録と違う実行になれば終了コード 3。
- `--by` は `time` (既定)・`steps`・`bytes`・`allocs`・`calls`。`--kind` は `段`・`API`・`kome`・`ゲスト`・`入口`・`参照実行`。
- V8 ではブロックの module のバイト列をいつも違えるので、同じゲストを繰り返しても新しいゲームの読み込みの費用で測る
  (docs/measurements.md「V8 の初回呼び出しと同じバイト列の使い回し」)。

## triage の JSON

一行の JSON。値が 0 の欄と空の一覧は書かない。時間はマイクロ秒。一覧は `-n` 行まで (既定 8)。

| 鍵 | 中身 |
| --- | --- |
| `end` | 終わり方 |
| `stop` | 止まった所の `eip` と呼び出しの連なり `stack` (外側から。境界の入口で止まったなら最後がその入口) |
| `missing` | 互換層に無い import の数 `count`、止めた `called` (`モジュール!名前`)、モジュールごとの一覧 `by_module` |
| `fallbacks`・`phases`・`apis` | 参照実行の理由・段・API の、含む時間の多い順 (`us`・`self_us`・`permille`・`calls`) |
| `modules` | ゲストのイメージごとの命令と時間 |
| `blocks` | 熱いブロック (`at`・`tier`・`calls`・`steps`・`exits`) |
| `experience` | 体感の指標 (`frames`・`frame_gap`・`input_to_frame`・`unanswered_inputs`・`sound_starved`・`sound_gap`・`peak`・`growth`) |
| `stats` | 翻訳の数 (`jit.*`・`fallback.*`・`run.*`) |
| `notes` | 閉じ忘れた枠・捨てた出来事 (記録を信じてよいか) |

## 体験版を取る (`fetch`)

目録 <https://a-kaibu.github.io/mirror/manifest.json> (約 500 MB) を curl で読みながら、落とせるファイル
(動画を除く) だけを作品名・ブランド名と合わせた索引 `index.tsv` にして置き場に残す (`--refresh` で取り直す)。
語が 8 字以上の 16 進なら SHA-256 の頭で、他は作品名・ブランド名・ファイル名で探す。一つに絞れたら落とし
(続きから取る)、SHA-256 と大きさを目録と照らしてから `files/` に置き、`games/<sha256>/` に展開する。ZIP は
`unzip -O CP932`、LZH・RAR・7z・CAB・EXE・分けた書庫は `7z` (`7zz`・`7za`)。置き場は `--cache`、無ければ
`SAKE_MIRROR_CACHE`、`XDG_CACHE_HOME/sake-mirror`、`HOME/.cache/sake-mirror`。

## レポート (`report`)

一つの HTML (外の資源を読まない)。

| 節 | 中身 |
| --- | --- |
| 概要 | 終わり方、全体の時間と命令、見せた画面の数、フレームの間隔・入力から表示まで・音が止まってから次に鳴るまで (中央 / 95% / 最大、仮想の時刻と実時間)、応えなかった入力、資源の最大と増え |
| 止まった所 | 停止の理由と、止まった所の呼び出しの連なり (境界の入口で止まったなら、その呼び出し元から) |
| 実装していない import | 互換層に無い関数の全て (最初に呼ばれた一つだけでなく)。呼ばれて止めたものを先に |
| 時系列 | 画面・押す入力・音の止まり・停止の印の列と、フレームの間隔と変わった資源の量の小さな図 (指すと値) |
| 段の内訳・API・記録した呼び出し | 段・参照実行・kome・入口の自分の時間と回数と一回の平均、API の時間と回数、`--args` の呼び出しの引数・EAX・最後のエラー |
| ゲスト | イメージごと・関数ごとの命令と時間、熱いブロック (段・回数・一回の命令・返った理由の内訳) |
| 翻訳の数・フレームグラフ | `jit.*`・`fallback.*`・`run.*` の数と、フレームグラフ |

## 体感の指標 (`sake_meter::experience::Experience::of`)

性能のゲートと `summary` が使う。時間はナノ秒。

| 値 | 意味 |
| --- | --- |
| `frames` | 見せた画面の数 |
| `frame_gap` (`_wall`) | 続く画面の間隔の分布 (仮想の時刻 / 実時間) |
| `input_to_frame` (`_wall`) | 画面を変えうる入力 (押す・離す・ホイール・キー) から次の画面までの分布 |
| `unanswered` | 次の画面が無かった入力の数 |
| `sound_starved`・`sound_gap` | 音の装置が空になった回数と、そこから同じ流れが次に鳴るまでの分布 |
| `peak`・`growth` | 資源の量 (ハンドル・スレッド・kome の物・時計・I/O・backing・ゲストのメモリ・翻訳・無効化・翻訳した命令・参照実行の命令・音の止まり) の最大と、最初からの増え |

## 枠

| 印 | 例 | 意味 |
| --- | --- | --- |
| `[段]` | 起動・実行・サービス・例外・待ち・入力・出力・I/Oの終端・後始末・Effectの処理・翻訳(baseline)・持ち上げ(SSA)・簡約・重複ロードの削減・生成(最適化の段)・読み込み(instantiate)・初回呼び出し・つなぎ・置き場を空にする・標本 | 実行統括と翻訳の段 (`sake_meter::Phase`) |
| `[参照実行]` | 冷たい入口・入口から訳せない・ブロックの途中の命令・周の入口への戻り | 参照実行器へ落ちた理由 (`sake_meter::Fallback`) |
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
sake-prof 2
meta unbalanced=<閉じ忘れ> clock_reads=<時計を読んだ回数> read_cost_ns=<一回の費用の見積もり> sampling=<間隔|none> dropped=<捨てた出来事>
row <自分の ns> <入った回数> <ゲストの命令> <自分の確保バイト> <自分の確保回数>\t<枠>;<枠>;…
block <入口> <段 b|o> <呼び出し> <命令> <返った理由ごとの回数を , で 6 つ>\t<イメージの中の位置>
stat <名前> <値>
missing <呼ばれた 0|1>\t<モジュール>\t<関数>
event <実時間 ns> <仮想の時刻 ns> <種類> …
```

- 行は木の節 (根からの枠の名前の連なり)。値は内側の枠を除いた自分の分。全ての行の命令の和は、
  実行した命令の数に等しい。
- `event` の種類は `frame`・`input`・`sound-open`・`sound`・`starved`・`gauges` (`名前=値` を全て)・`call`
  (`call <API> <EAX|-> <最後のエラー|?|-> <引数|->\t<呼び出し元>`。`-` はまだ戻っていない)・`stop`
  (`stop <EIP>\t<理由>\t<連なり;…>`)。出来事は既定で 2^20 個まで持ち、超えた分は `dropped` に数える。
- `read_cost_ns` は記録を作るときに時計を 64 回読んで見積もる。`top` の注意の行に、計測そのものの費用の
  見積もり (時計を読んだ回数 × 一回の費用) と全体に対する割合を出す。

## 確保の数

`sake prof run` は大域のアロケータを包み (`crates/sake-prof/src/alloc.rs`、unsafe は
architecture.toml が許す)、枠ごとの確保のバイト数と回数を数える。Node の記録は確保を数えない
(Rust 側の確保の経路はネイティブと同じなので、確保はネイティブの記録で読む)。

## 約束

- 製品のコードは、関数の中で入った枠を同じ関数の中で同じ数だけ閉じる。`Phase`・`Gauge`・
  `InputKind`・`Fallback`・`BlockExit` の `ALL` は全てどこかで使う。`run/observe.rs` の self を取る関数は
  最初の文が `if !X::METERED`。計測器へ出来事・引数・実装していない import・数を渡す呼び出しは sake では
  `run/observe.rs` にだけ書く。
- 実行器 (`Executor`) は計測器を持つか (`meter`)、計測するか (`METERED`)、翻訳の数 (`counts`) を必ず答える
  (既定の実装を持たない。新しい実行器が計測器を落とすとコンパイルできない)。
