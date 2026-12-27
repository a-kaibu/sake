# 責務と依存方向

sake は、32 ビットの Windows の実行ファイルを、kome (komodaru/kome) の上で動かすランタイムである。
この文書は、sake の各部が何を所有するか、どうつながるかを定める。機械で確かめられる規則は
型と `sake-lint` と CI が確かめる (各節の「検査」)。

## 依存方向

依存の正本は `architecture.toml` で、crate ごとに役割 (`about`) と依存してよいものを書く。依存は表の向きにだけ流れ、kome は
sake を参照しない。

- sake-cpu (x86-32 の意味定義と参照実行器) は `no_std` で、OS の API、ホスト、kome を知らない。
- kome はワークスペースの一か所で、40 桁の revision で固定する (記録に書く番号は試験が照らす)。
  更新するときは、縦断シナリオ (`crates/sake/tests/headless.rs`) と Windows 実機の比較を通す。
- sake-testkit (ゲストのビルド) は試験からだけ使う。sake-lint は製品の crate に依存しない。
- `checks/x86-oracle` は `unsafe` を使う (実機で命令を動かす) ので、ワークスペースの外に置く。
- crate ごとに許す依存、unsafe、ホストの I/O に触れてよいファイル、実時間を読んでよいファイル、
  可変な大域の状態は `architecture.toml` に書く。sake-lint の dependencies・host-io・real-time・mutable-globals が
  実際の依存とコードを表に照合し、unsafe は rustc が禁じる。新しい crate は表へ足してから作る。
- 副作用は注入する。ファイル・時計・コンソール・入力・音・画面は `sake::host` の trait
  (Storage・Clock・Console・Control・Speaker・Screen・Browser・Input) で渡し、他のコードは状態を値として
  引数で受ける。実ホスト (`host/native.rs`、sake-node の `host.rs`) だけが OS や JavaScript に触れ、
  試験は偽のホスト (sake-host-fake) を渡すので、同じ実行を何本でも並べて走らせられる。
  host-io は Path の問い合わせ (exists・metadata など)、外の関数の宣言、panic の hook も I/O と
  数え、mutable-globals は thread_local! とプロセスで共有する static を表のファイルにだけ許す。
- Direct3D 9 の描く命令は面 (`win::drawing::Drawing`) に溜め、アプリが画素を読むとき (GetRenderTargetData・StretchRect・標本・ウィンドウの
  DC) に初めて塗る。描けるかと戻り値は溜める前に決める。見せた画面は命令の列のまま `host::Shown::Drawing` でホストへ渡り、GPU を持つ
  ホストが描き、画素の要るホストは `Shown::pixels` で塗る。
- 試験は並べて走っても互いを壊さない: 一時ディレクトリは `sake_harness::Scratch`
  (作るときに名前を取るので重ならず、落とすと消える) だけで作り、作業ディレクトリと環境変数を
  書き換えず、試験はプロセスで共有する可変な static を持たない (一度だけ数える値は試験の中で
  数えて引数で渡す)。
- 順序と結果は実行ごとに同じ: 種が乱数のハッシュの入れ物 (HashMap・HashSet・
  RandomState・DefaultHasher) を使わず、BTreeMap・BTreeSet・Vec を使う。clippy.toml の disallowed-types が
  名前の解決で禁じ、CI の clippy がワークスペースの外の検査と fuzz にも当てる。

## 不正な操作を記述できない API

原則: 誤った使い方は、実行時に拒むより先に、書けない形にする。型・所有・可視性で書けなくできるものはそれで防ぎ、
書けてしまう残りは実行時に拒み、試験で確かめる。Rust はデータ競合を防ぐが、競合状態 (操作の
順序や、途中の状態を誰が見るかで結果が変わる誤り) は、状態を持つ者と、その者ができる操作を型で限らないと防げない。

| 誤り | 書けなくする形 | 検査 |
| --- | --- | --- |
| 互換層・サービスが kome の時刻を進める。期限を一部だけ処理した途中の状態で、互換層がサービスの呼び出し・I/O の完了・入力を入れる (レビュー ada52fb7 §1 P1) | kome の時刻を進める口は権利 `kome::Timekeeper` にだけあり、実行統括 (`Runtime`) が非公開の欄に一つだけ持つ。互換層へ貸す環境 (`Env`) は `&mut Kernel` だけを持つ。権利で進めるのは `Runtime::advance` だけで、`more` が偽になるまで繰り返すので、途中の状態は実行統括の外へ出ない | 試験 `sake::deadlines` (目安 1 から既定まで、結果が同じ) |
| `&` を持つ者が状態を書き換える。別名を通した書き換えと、書き換えの途中の状態を別の者が読む | 実行統括・互換層・CPU・最適化の段は、状態を値で持ち `&mut` で変える。内側の可変性・錠・原子変数・スレッドを持ち込まない (借用検査が別名と書き換えを分けるので、GhostCell のような型は要らない) | 借用検査。大域の状態は lint `mutable-globals` |
| 互換層がホストの読み書きを直に始め、kome の I/O 要求 (待機・取消・完了の通知) を通らない | 記憶域を `host::Namespace` (同期の名前空間) と `host::Transfers` (転送) に分け、互換層の `Env` は `host::Immediate` (名前空間と時計) だけを借りる | `Env::host` の compile_fail の doctest |
| 試験が並べて走って互いの状態を壊す | 副作用はホストの trait で注入し、可変な大域の状態は表のファイルにだけ許す | lint `host-io`・`mutable-globals` |

ロックの順序: 実行統括は一つのスレッドで動き、錠を持たない。順序を取り違える錠が無いので、
lock_ordering のような順序の型は持たない。並べて動かす参照ホストは kome の `kome-host-std` で、錠は一つだけである
(kome の docs/architecture.md)。

## 所有するもの

| 部分 | 所有するもの | 場所 | 所有しないもの |
| --- | --- | --- | --- |
| 命令 | x86-32 の命令の意味、フラグ、例外、解読 | `crates/sake-cpu` | メモリの対応づけ、API |
| Arm64 の命令 | AArch64 (EL0) の整数・浮動小数点・SIMD の命令の意味、解読、排他の印 | `crates/sake-arm64` | メモリの対応づけ、OS の呼び出し |
| CNG の公開鍵 | 鍵の並びの読み書き、署名の確かめ、鍵の表 | `crates/sake-cng-core` | ゲストのメモリ、ハンドルの割り当てのうち提供者の分 |
| 解析 | PE のバイト列から配置前のイメージ | `crates/sake-pe/src/lib.rs` | アドレス空間 |
| 配置 | 基底の選択、再配置、import の解決、ページの権限 | `crates/sake/src/load.rs` | import 先の意味 |
| Personality | ハンドルの数値、スレッド環境 (TEB/PEB) の ABI、stdcall、最後のエラー、例外の扱い、各 API の契約 | `crates/sake/src/win` | 資源の寿命と待機 (kome)、ファイルの内容 (ホスト) |
| サービス | 開いたファイル、位置、共有の条件、未完了の要求との寿命 | `crates/sake-winfiles` | 名前の書式 |
| ホスト | 記憶域・時計・コンソールの契約、偽物 (制御できる) と実物 | `crates/sake-host` | ゲストの値 |
| メモリの経路 | kome の対応づけ (`translate`) と実体の内容をつなぐ | `crates/sake-mem/src/mem.rs` | 権限の判断 (kome) |
| 保存の形式 | 状態の型をバイト列にする並べ方と、開き直せる約束の範囲 ([save.md](save.md)) | `crates/sake-save` | 何を保存するか (状態の型の側) |
| 画面の木 | 画面の部品の役割・名前・状態・押せる点の値の木と、文字の形と、名指し | `crates/sake-scene` | ウィンドウの状態 (`sake-user32` の `scene.rs` と `sake-x11` が木にする) |
| X11 のサーバー | 接続ごとのバイト列から、ウィンドウの木・出来事・返事を作り、画面を木にする。正しさは Xvfb との比較で決める | `crates/sake-x11` | ソケットとゲスト |
| D-Bus | 型の署名・値・見出しを読み書きし、接続ごとのバイト列を受けて認証・名前・配送をする。正しさは dbus-daemon との比較で決める | `crates/sake-dbus` | ソケットとゲスト |
| AT-SPI | アクセシビリティのバスを持ち、アプリの登録を登録先として受ける | `crates/sake-atspi` | ソケットとゲスト |
| エージェントの操作 | `sake agent` の命令の読み取り、ゲストが入力を待つまで進めること、押す入力 (Linux は X11 のサーバーをソケットにつなぐ) | `crates/sake-cli/src/agent.rs`・`agent/` | 木の作り方 |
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
  DLL ごとの `cases.rs` の列挙に載せる。
- ゲストの中の例外は、Windows の x86 と同じく FS:[0] の例外ハンドラの連なりへ配る
  (`win/kernel32/seh/`: RtlDispatchException・RtlUnwind・スレッドの底の登録と未処理の例外の関数、
  SafeSEH の表と NO_SEH の像)。どのハンドラも処理しなければ例外の番号でプロセスを終わらせる。
  検査: `guest/seh*.golden`。

## 確かめ方

| 何を | どう | 場所 |
| --- | --- | --- |
| 命令の意味 | 同じ命令を実機 (x86-64 の 32 ビットの命令) で動かして比べる、20 万通り | `checks/x86-oracle` |
| Arm64 の命令の意味 | 整数の計算は、公式の Arm のモデルから Isla が導いた式と全ての値で等しいことを Kani で示す。浮動小数点の比較・変換・単精度の和と積は、CBMC の IEEE 754 の演算と等しいことを Kani で示す。他は、公式のモデル (Sail) の記録と比べ、週次で乱数の命令 400 万件を比べる | `crates/sake-arm64/src/proofs.rs`、`crates/sake-arm64/src/fp/proofs.rs`、`crates/sake-arm64/tests/arm64`、`checks/arm64-oracle` |
| 演算と解読が止まらない | Kani で全ての入力 | `crates/sake-cpu/src/proofs.rs` |
| 実行器の契約 | 失敗した命令は状態を変えない、境界・実行量 | `crates/sake-cpu/tests/exec.rs` |
| Windows と同じ結果 | 同じ実行ファイルを Windows 実機・sake の実ホスト・偽ホストで動かし、`guest/headless.golden` と終了コードを比べる | CI `windows`、`crates/sake/tests` |
| ホストの振る舞いに依らない | 遅れ・短い転送・重複・失敗・取消の無視・実行の速さを変える (PBT) | `crates/sake/tests/headless.rs` |
| 資源の上限 | スレッド・実体のバイト数の上限で、ゲストの中の失敗または `Hung` になり、資源が残らない | 同上 |
| 規則 | 違反を検出することを、見本のリポジトリの自己試験で確かめる | `crates/sake-lint` |
