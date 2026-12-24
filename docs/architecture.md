# 責務と依存方向

sake は、32 ビットの Windows の実行ファイルを、kome (komodaru/kome) の上で動かすランタイムである。
この文書は、sake の各部が何を所有するか、どうつながるかを定める。機械で確かめられる規則は
`sake-lint` と CI が確かめる (各節の「検査」)。

## 依存方向

依存の正本は `architecture.toml` で、下の表はそこから生成する (lint `architecture-doc`)。依存は表の向きにだけ
流れ、kome は sake を参照しない。

<!-- 生成: architecture.toml から `cargo run -q -p sake-lint -- architecture-doc` が書く。手で書き換えない -->

| crate | 役割 | 依存してよいもの (architecture.toml の dependencies) |
| --- | --- | --- |
| `sake-arm64` | Arm64 (AArch64、EL0) の命令の意味と参照実行器。OS・ホスト・kome を知らない | `flux-rs`、`sake-isa` |
| `sake-isa` | CPU の種類に依らない語彙: 番地の幅を型に持つメモリアクセス、その失敗、境界の範囲 | `flux-rs` |
| `sake-cpu` | x86-32 の命令の意味と参照実行器。OS・ホスト・kome を知らない | `flux-rs`、`sake-isa` |
| `sake-x64` | x86-64 (64 ビットモード) の命令の意味と参照実行器。32 ビットまでの演算は sake-cpu の式を使う | `flux-rs`、`sake-cpu`、`sake-isa` |
| `sake-guestmem` | ゲストのメモリの約束: 頁の大きさ、内容を置く領域、頁の世代、速い経路の表の配置。実行時と翻訳器が共に使う | `flux-rs`、`sake-isa` |
| `sake-core` | OS の人格に依らない土台: ホストの口の契約、実行器の契約と参照実行器、障害 | `flux-rs`、`kome`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-mem`、`sake-meter` |
| `sake-mem` | ゲストのメモリの内容と、命令ごとのアクセスの経路、その上の参照実行器の実行。最適化して作る (PR の試験の sake は最適化しない) | `flux-rs`、`kome`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-x64` |
| `sake-files` | Unix のファイルの意味: 名前の探し方、リンク、権限、開いたファイルと記述子の表。番号を持たず、OS ごとの違いは型の付いた規則で受け取る | `flux-rs`、`sake-guestmem` |
| `sake-process` | Unix の Personality の共通の土台: 使われている範囲の表と、kome の上の一つのプロセス (アドレス空間と実行の一回分)。システムコールの番号と CPU の種類を知らない | `flux-rs`、`kome`、`sake-core`、`sake-guestmem`、`sake-isa`、`sake-mem` |
| `sake-mac` | Mac Personality: 静的な x86-64 の Mach-O を kome の上で動かす。システムコールの番号・errno・シグナルの決め方はここだけが持つ | `flux-rs`、`kome`、`sake-core`、`sake-cpu`、`sake-files`、`sake-guestmem`、`sake-macho`、`sake-mem`、`sake-process`、`sake-x64` |
| `sake-image` | 絵の画素: 形式・形式の間の変換・パレット・切り抜きと向きの変換。Windows の WIC と同じ画素を出す純粋な計算 | `flux-rs`、`weezl`、`zlib-rs`、`zune-jpeg` |
| `sake-macho` | Mac の実行ファイル (Mach-O、x86-64) の読み込み: バイト列から、始めるときのメモリ・入口・スタックを決める純粋な計算 | `flux-rs`、`sake-guestmem` |
| `sake-mpeg1` | MPEG-1 の復号: 多重化、映像、音の層 II。Windows の復号器と同じ画素と標本を出す純粋な計算 | `flux-rs` |
| `sake-gl` | Windows の OpenGL 1.1 のソフトウェアの実装 (GDI Generic) と同じ値を出す純粋な計算 | `flux-rs`、`libm` |
| `sake-win16` | 16 ビットの Windows の実行ファイル (NE) の読み取り (セグメント・再配置・入口・名前・資源) と、局所ヒープ、16 ビットと 32 ビットのハンドル・構造体・メッセージの対応。OS・ホスト・kome を知らない純粋な計算 | `flux-rs` |
| `sake-win64` | x64 の Windows の例外が使う、スタックの巻き戻し (.pdata・.xdata) の計算。OS・ホスト・kome を知らない | `flux-rs`、`sake-isa`、`sake-x64` |
| `sake-ssa` | Guest SSA: 基本ブロックの値・メモリの作用・statepoint、持ち上げ、実行、簡約、翻訳の検証の問い | `flux-rs`、`sake-arm64`、`sake-cpu`、`sake-isa`、`sake-x64` |
| `sake-shape` | 書体の表による文字の組み立て (harfrust)。グリフの番号の並びと書体の表だけを見る | `flux-rs`、`harfrust` |
| `sake-variant` | VARIANT の型の変換と演算の計算。ゲストのメモリも状態も知らない | `flux-rs`、`sake-cpu`、`sake-mem`、`proptest` (feature が選ぶときだけ) |
| `sake-vector` | Direct2D の図形の計算と実数の演算。状態も OS も知らない | `flux-rs`、`libm`、`sake-cpu`、`sake-mem`、`sake-raster`、`proptest` (feature が選ぶときだけ) |
| `sake-font` | TrueType の解析、ヒンティング命令の実行、ClearType の描画。フォントのバイト列だけを見る | `flux-rs`、`sake-raster`、`libm` (feature が選ぶときだけ)、`proptest` (feature が選ぶときだけ)、`sake-testkit` (feature が選ぶときだけ) |
| `sake-shader` | シェーダーのバイトコードの解析と HLSL の前処理。バイト列だけを見る | `flux-rs`、`sake-cpu`、`sake-mem`、`proptest` (feature が選ぶときだけ) |
| `sake-pe` | PE (exe・DLL の形式) の解析。バイト列だけを見る | `flux-rs`、`kome`、`sake-mem`、`sake-win64`、`proptest` (feature が選ぶときだけ)、`sake-crt` (feature が選ぶときだけ) |
| `sake-raster` | 画素と 3D の描画の純粋な計算。ゲストの状態もホストも持たない | `flux-rs`、`libm`、`sake-cpu`、`sake-mem`、`proptest` (feature が選ぶときだけ) |
| `sake` | Windows Personality、ローダ、実行統括、ホストの境界 | `flux-rs`、`kome`、`libm`、`md-5`、`sake-core`、`sake-cpu`、`sake-crt`、`sake-gl`、`sake-guestmem`、`sake-image`、`sake-isa`、`sake-mem`、`sake-meter`、`sake-mpeg1`、`sake-pe`、`sake-raster`、`sake-shader`、`sake-font`、`sake-vector`、`sake-variant`、`sake-shape`、`sake-win16`、`sake-win64`、`sake-x64`、`sha1`、`sha2`、`zerocopy`、`linkme` (feature が選ぶときだけ)、`proptest` (feature が選ぶときだけ)、`sake-testkit` (feature が選ぶときだけ)、`sake-unit-macros` (feature が選ぶときだけ) |
| `sake-unit` | sake の単体試験を、一度だけ作った sake のライブラリから走らせる試験の実行ファイル (変えた所だけの試験) | `sake` |
| `sake-unit-macros` | sake の単体試験を、試験の実行ファイルでなくライブラリの中に集める `#[test]`。sake の feature `unit` だけが使う | (なし) |
| `sake-host-fake` | 制御できるホスト: 時刻は仮想で、完了の遅れ・部分結果・失敗・取消の扱い・重複通知を指定できる。試験と数のゲートが渡す | `flux-rs`、`kome`、`sake` |
| `sake-host-native` | OS の機能を使うホスト: ディレクトリ一つを記憶域の根にし、実時間で待ち、標準出力へ書く。地方時は jiff で読む | `flux-rs`、`jiff`、`kome`、`sake`、`sake-meter` |
| `sake-cli` | sake のコマンド: 実行ファイルを OS のホストで実行し、記録・再生・縮小する。計測 (prof) と数のゲート (bench) も同じ実行ファイルが持ち、大域のアロケータは確保を数える | `flux-rs`、`getrandom`、`sake`、`sake-bench`、`sake-files`、`sake-guestmem`、`sake-host-native`、`sake-linux`、`sake-mac`、`sake-prof` |
| `sake-linux` | Linux Personality: 静的リンクの i386 と Arm64 の ELF を kome の上で動かす。システムコールの番号と意味はここだけが持つ | `flux-rs`、`kome`、`sake-arm64`、`sake-core`、`sake-cpu`、`sake-files`、`sake-guestmem`、`sake-isa`、`sake-mem`、`sake-process` |
| `sake-jit` | 翻訳の統括 (sake-wasm) を sake の実行器にする継ぎ目。sake は翻訳器を知らず、前段がこれを注入する | `flux-rs`、`sake`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-meter`、`sake-wasm` |
| `sake-runner` | 試験の実行の入口: 偽のホストの上で、参照実行器か wasmi で動かす翻訳した実行器がゲストを終わるまで動かす。型の引数を持たず、sake の全体を一度だけ作る | `sake`、`sake-host-fake`、`sake-jit`、`sake-wasmi` |
| `sake-harness` | 試験の共通の道具 (乱数、試験のメモリ、無作為な入口の状態、並べて走っても重ならない一時ディレクトリ)。製品のコードは依存しない | `sake-arm64`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-x64` |
| `sake-guestbuild` | ゲストの C を clang・lld-link・llvm-dlltool で i686 の実行ファイルと DLL にする (build.rs から使う)。CI の Windows のジョブは、確かめるゲストだけを native-guest で作って動かす | `serde`、`toml` |
| `sake-crt` | C のランタイムの DLL (guest/crt/ の C をビルドしたもの)。ゲストのメモリに置いて動かす | `sake-guestbuild` |
| `sake-testkit` | ゲストのビルドと試験用の実行ファイル | `sake-guestbuild`、`sha2` |
| `sake-rawread-ci` | Windows CI が使う rawread の実ホストの照合。製品の依存や引数を増やさない | `sake`、`sake-host-native`、`sake-testkit` |
| `sake-lint` | 設計上の規則の検査 | `proc-macro2`、`quote`、`serde`、`syn`、`toml` |
| `sake-census` | 生成した命令を数える: 最適化の段の Wasm を種類ごとに (全てと筋で)、Guest SSA を本筋・フラグ・出口の仕事に分けて。生成命令数のゲートとプロファイラーが使う | `sake-ssa`、`sake-wasm`、`wasmparser` |
| `sake-meter` | プロファイラーの計測点 (枠の種類・計測器の約束) と、枠の入れ子を木に集める記録器・記録の形式。時計と確保の数えは使う側が与える | `flux-rs` |
| `sake-prof` | プロファイラー (`sake prof` のコマンド): 計測した実行と再生、記録の表・畳んだ連なり・フレームグラフ・レポート・要約・比較、体験版の取得。確保を数える大域のアロケータを持つ | `sake`、`sake-host-native`、`sake-jit`、`sake-meter`、`sake-wasm`、`sake-wasmi`、`sha2` |
| `sake-bench` | 性能を数で守るゲート (`sake bench` のコマンド): 試験のゲストを偽のホストで動かし、命令・確保・翻訳・参照実行器へ落ちた理由・ホストの境界・段の回数を変更前の作業木で測った数と照らす | `kome`、`sake`、`sake-harness`、`sake-host-fake`、`sake-jit`、`sake-meter`、`sake-census`、`sake-prof`、`sake-ssa`、`sake-testkit`、`sake-wasm`、`sake-wasmi` |
| `sake-wasm` | コンパイラ: 命令の意味定義から基本ブロックの Wasm を作る (baseline と、Guest SSA からの最適化の段。最適化の段は分岐でつながるブロックを一つの関数にまとめる)。Wasm を動かすのはホスト | `flux-rs`、`sake-arm64`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-meter`、`sake-ssa`、`sake-x64`、`wasm-encoder` |
| `sake-wasmi` | 翻訳したブロックを wasmi で動かす実行器。メモリの import は呼び出しを中断してホストのメモリで答える | `flux-rs`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-wasm`、`wasmi` |
| `sake-node` | Node (V8) のホストの Rust 側: JavaScript の import の上の Host と、翻訳したブロックを V8 で動かす実行器 | `flux-rs`、`kome`、`sake`、`sake-cpu`、`sake-guestmem`、`sake-isa`、`sake-jit`、`sake-linux`、`sake-mac`、`sake-meter`、`sake-ssa`、`sake-wasm` |

<!-- 生成ここまで -->

- sake-cpu (x86-32 の意味定義と参照実行器) は `no_std` で、OS の API、ホスト、kome を知らない。検査: lint `ARCH001-dependencies`。
- kome はワークスペースの一か所で、40 桁の revision で固定する。検査: lint `kome-pinned`。
  更新するときは、縦断シナリオ (`crates/sake/tests/headless.rs`) と Windows 実機の比較を通す。
- sake-testkit (ゲストのビルド) は試験からだけ使う。sake-lint は製品の crate に依存しない。
- `checks/x86-oracle` は `unsafe` を使う (実機で命令を動かす) ので、ワークスペースの外に置く。
- crate ごとに許す依存、unsafe、ホストの I/O に触れてよいファイル、実時間を読んでよいファイル、
  可変な大域の状態は `architecture.toml` に書く。sake-lint の ARCH の規則 (ARCH001 依存、
  ARCH002 ホストの I/O、ARCH003 実時間、ARCH004 可変な大域の状態、ARCH005 unsafe) が、
  実際の依存とコードを表に照合する。新しい crate は表へ足してから作る。
- 副作用は注入する。ファイル・時計・コンソール・入力・音・画面は `sake::host` の trait
  (Storage・Clock・Console・Control・Speaker・Screen・Browser・Input) で渡し、他のコードは状態を値として
  引数で受ける。実ホスト (`host/native.rs`、sake-node の `host.rs`) だけが OS や JavaScript に触れ、
  試験は偽のホスト (sake-host-fake) を渡すので、同じ実行を何本でも並べて走らせられる。
  ARCH002 は Path の問い合わせ (exists・metadata など)、外の関数の宣言、panic の hook も I/O と
  数え、ARCH004 は thread_local! とプロセスで共有する static を表のファイルにだけ許す。
- Direct3D 9 の描く命令は面 (`win::drawing::Drawing`) に溜め、アプリが画素を読むとき (GetRenderTargetData・StretchRect・標本・ウィンドウの
  DC) に初めて塗る。描けるかと戻り値は溜める前に決める。見せた画面は命令の列のまま `host::Shown::Drawing` でホストへ渡り、GPU を持つ
  ホストが描き、画素の要るホストは `Shown::pixels` で塗る (lint drawing-deferred)。
- 試験は並べて走っても互いを壊さない (ARCH006): 一時ディレクトリは `sake_harness::Scratch`
  (作るときに名前を取るので重ならず、落とすと消える) だけで作り、作業ディレクトリと環境変数を
  書き換えず、試験はプロセスで共有する可変な static を持たない (一度だけ数える値は試験の中で
  数えて引数で渡す)。
- 順序と結果は実行ごとに同じ: 種が乱数のハッシュの入れ物 (HashMap・HashSet・
  RandomState・DefaultHasher) を使わず、BTreeMap・BTreeSet・Vec を使う。clippy.toml の disallowed-types が
  名前の解決で禁じ、CI の clippy がワークスペースの外の検査と fuzz にも当てる (sake-lint clippy-disallowed)。

## 不正な操作を記述できない API

原則: 誤った使い方は、実行時に拒むより先に、書けない形にする。型・所有・可視性で書けなくできるものはそれで防ぎ、
書けてしまう残りだけを実行時に拒み、その形を sake-lint で守る。Rust はデータ競合を防ぐが、競合状態 (操作の
順序や、途中の状態を誰が見るかで結果が変わる誤り) は、状態を持つ者と、その者ができる操作を型で限らないと防げない。

| 誤り | 書けなくする形 | 検査 |
| --- | --- | --- |
| 互換層・サービスが kome の時刻を進める。期限を一部だけ処理した途中の状態で、互換層がサービスの呼び出し・I/O の完了・入力を入れる (レビュー ada52fb7 §1 P1) | kome の時刻を進める口は権利 `kome::Timekeeper` にだけあり、実行統括 (`Runtime`) が非公開の欄に一つだけ持つ。互換層へ貸す環境 (`Env`) は `&mut Kernel` だけを持つ。権利で進めるのは `Runtime::advance` だけで、`more` が偽になるまで繰り返すので、途中の状態は実行統括の外へ出ない | lint `deadlines-caught-up`、試験 `sake::deadlines` (目安 1 から既定まで、結果が同じ) |
| `&` を持つ者が状態を書き換える。別名を通した書き換えと、書き換えの途中の状態を別の者が読む | 実行統括・互換層・CPU・最適化の段は、状態を値で持ち `&mut` で変える。内側の可変性・錠・原子変数・スレッドを持ち込まない (借用検査が別名と書き換えを分けるので、GhostCell のような型は要らない) | lint `owned-state` |
| 互換層がホストの読み書きを直に始め、kome の I/O 要求 (待機・取消・完了の通知) を通らない | 記憶域を `host::Namespace` (同期の名前空間) と `host::Transfers` (転送) に分け、互換層の `Env` は `host::Immediate` (名前空間と時計) だけを借りる | `Env::host` の compile_fail の doctest |
| 試験が並べて走って互いの状態を壊す | 副作用はホストの trait で注入し、可変な大域の状態は表のファイルにだけ許す | lint ARCH002・ARCH004・ARCH006 |

ロックの順序: 実行統括は一つのスレッドで動き、錠を持たない (`owned-state`)。順序を取り違える錠が無いので、
lock_ordering のような順序の型は持たない。並べて動かす参照ホストは kome の `kome-host-std` で、錠は一つだけである
(kome の docs/architecture.md)。

## 所有するもの

| 部分 | 所有するもの | 場所 | 所有しないもの |
| --- | --- | --- | --- |
| 命令 | x86-32 の命令の意味、フラグ、例外、解読 | `crates/sake-cpu` | メモリの対応づけ、API |
| Arm64 の命令 | AArch64 (EL0) の整数・浮動小数点・SIMD の命令の意味、解読、排他の印 | `crates/sake-arm64` | メモリの対応づけ、OS の呼び出し |
| 解析 | PE のバイト列から配置前のイメージ | `crates/sake-pe/src/lib.rs` | アドレス空間 |
| 配置 | 基底の選択、再配置、import の解決、ページの権限 | `crates/sake/src/load.rs` | import 先の意味 |
| Personality | ハンドルの数値、スレッド環境 (TEB/PEB) の ABI、stdcall、最後のエラー、例外の扱い、各 API の契約 | `crates/sake/src/win` | 資源の寿命と待機 (kome)、ファイルの内容 (ホスト) |
| サービス | 開いたファイル、位置、共有の条件、未完了の要求との寿命 | `crates/sake/src/svc` | 名前の書式 |
| ホスト | 記憶域・時計・コンソールの契約、偽物 (制御できる) と実物 | `crates/sake/src/host` | ゲストの値 |
| メモリの経路 | kome の対応づけ (`translate`) と実体の内容をつなぐ | `crates/sake-mem/src/mem.rs` | 権限の判断 (kome) |
| 実行統括 | Effect とホストの完了と実行器の停止から、次の操作を選ぶ | `crates/sake/src/run.rs` | 個々の API |

## 実行の流れ

1. `pe::parse` が解析し、`Windows::start` が kome のプロセスを作り、`load::place` が配置する。
   利用者が使えない範囲 (0 から 64 KiB、境界、カーネルと共有する領域から上) は予約で塞ぐ。
2. 実行統括は `grant` で実行権を借り、`sake_cpu::exec::run` で命令を実行する。境界
   (0x7FF00000 から 0x7FF0FFFF、16 バイトごとの入口) に入ると止まる。入口 0 はスレッドの
   開始関数からの復帰、それ以外は import である。
3. 止まった理由ごとに `relinquish` する (`Preempted` か `Trapped`)。`Trapped` ならサービス中の
   スレッドとして、互換層が API を処理するか、例外を扱う。
4. 同期の読み書きは kome の I/O 要求になる。スレッドは自分の通知の資源を待ち、実行統括が
   `IoSubmit` でホストへ渡し、完了を `complete` で伝える。互換層がゲストのバッファと転送量を
   書いてから `publish_io` し、待機が解ける。短い転送は実行統括が続きを出してつなぐ。
   ホストの記憶域は二つに分かれる。中身を運ぶ読み書き (`host::Transfers`: submit・cancel・poll) は
   この kome の I/O 要求の道だけを通り、実行統括だけが呼ぶ。名前空間の操作 (`host::Namespace`: 開く・閉じる・
   ディレクトリを作る・消す・並べる) と時計 (`host::Clock`) はデータを運ばないので同期で答え、互換層の
   FindFirstFile・GetFileVersionInfo・LoadLibrary の存在の確かめ・フォルダの操作・CreateFile が直に呼ぶ。
   ブラウザのホストは手元のファイルの一覧 (名前・種類・長さ) から同期で答え、中身は転送で取りに行く。
   互換層の `Env` はホストを `host::Immediate` (名前空間と時計) としてだけ借りるので、転送を直に始める
   コードは書けない (`Env::host` の compile_fail の doctest)。
5. 実行できるスレッドが無ければ、kome の期限とホストの完了の早い方まで時計を進める。どちらも
   無ければ `End::Hung` で止まる。
6. `ProcessReclaimed` の後、kome の資源・実体・未完了の要求・ハンドルが残っていないことを
   確かめる (`Broken::Leak`)。

## 終わり方を潰さない

`End` は、ゲストの結果 (`Exited`)、対応範囲の外 (`Unsupported`)、壊れた実行ファイル
(`BadImage`)、待つものが無い (`Hung`)、実行量の上限 (`StepLimit`)、資源の上限 (`Limit`)、
ホストの失敗 (`Host`)、ランタイムの障害 (`Broken`) を分ける。

- 扱わない使い方は、推測した値をゲストへ返さず `Unsupported::Api` で止める。全ての場合を
  `docs/apis.toml` に載せる。検査: lint `api-ledger`。
- ゲストの中の例外は、Windows の x86 と同じく FS:[0] の例外ハンドラの連なりへ配る
  (`win/kernel32/seh/`: RtlDispatchException・RtlUnwind・スレッドの底の登録と未処理の例外の関数、
  SafeSEH の表と NO_SEH の像)。どのハンドラも処理しなければ例外の番号でプロセスを終わらせる。
  検査: `guest/seh*.golden` と lint `guest-seh`。

## 確かめ方

| 何を | どう | 場所 |
| --- | --- | --- |
| 命令の意味 | 同じ命令を実機 (x86-64 の 32 ビットの命令) で動かして比べる、20 万通り | `checks/x86-oracle` |
| Arm64 の命令の意味 | 整数の計算は、公式の Arm のモデルから Isla が導いた式と全ての値で等しいことを Kani で示す。浮動小数点の比較・変換・単精度の和と積は、CBMC の IEEE 754 の演算と等しいことを Kani で示す。他は、公式のモデル (Sail) の記録と比べ、週次で乱数の命令 400 万件を比べる | `crates/sake-arm64/src/proofs.rs`、`crates/sake-arm64/src/fp/proofs.rs`、`crates/sake-arm64/tests/arm64`、`checks/arm64-oracle` |
| 演算と解読が止まらない | Kani で全ての入力 | `crates/sake-cpu/src/proofs.rs`、`docs/proofs.tsv` |
| 実行器の契約 | 失敗した命令は状態を変えない、境界・実行量 | `crates/sake-cpu/tests/exec.rs` |
| Windows と同じ結果 | 同じ実行ファイルを Windows 実機・sake の実ホスト・偽ホストで動かし、`guest/headless.golden` と終了コードを比べる | CI `windows`、`crates/sake/tests` |
| ホストの振る舞いに依らない | 遅れ・短い転送・重複・失敗・取消の無視・実行の速さを変える (PBT) | `crates/sake/tests/headless.rs` |
| 資源の上限 | スレッド・実体のバイト数の上限で、ゲストの中の失敗または `Hung` になり、資源が残らない | 同上 |
| 規則 | 壊して検出することを自己試験で確かめる | `crates/sake-lint` |
