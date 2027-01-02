# コードの書き方

誤りは、型・可視性・crate の境で書けなくする。書けてしまうものは試験で確かめる。どちらもできない約束だけを `sake-lint` に置く。
各部が何を持つかは [architecture.md](architecture.md) にある。

## API の引数

- 処理の関数は、生の `u32`・`i32` を引数に取れない。`FromArg` を実装した型だけが表の行に書ける (`crates/sake/src/win/args.rs`)。
- 文字列は `TextIn<Ansi>`・`TextOut<Wide>` のように、読むか書くかと文字の幅を型に持つ。番地・ハンドル・大きさ・旗も、使い方ごとの型にする。
- 合う型が無ければ、`word_args!` に一行を足す。意味の違う値を、形が同じというだけで同じ型にしない。
- 符号のある値は `i32` の側、無い値は `u32` の側に足す。途中で変えると、負の数の扱いが黙って変わる。
- 型は境 (API の引数、crate の外へ出す関数と欄) で使う。関数の中の計算は、数のままでよい。

## 32 ビットと 64 ビットの両方の幅

処理の関数は一つで、32 ビットと x64 の両方の呼び出しを受ける形に、DLL ごとに移している。手本は `sake-advapi32` の bcryptprimitives (`ProcessPrng`)。

- 表の行は `api!(Dll, "名前", portable 処理)` と書く。引数の型は全て `sake::win::portable::Portable` で、一つの引数が一つの 64 ビットの値になる。
  x64 のプログラムはこの行を値の幅を変えずに呼ぶ。x64 から呼べるのはこの形の行だけ。
- 型には、スロットの読み方を一つ決める。下の 32 ビットだけを読む値 (ハンドル・番号・旗) は `sake::portable_low!(型)`、番地を持つ値
  (文字列・構造体の番地) は `sake::portable_address!(型)`、ポインタの幅の値は `Portable` を手で実装する。読み方が型の表の引数の種類と
  合うことは、`crates/sake-windows/tests/shelf.rs` の `portable_arguments_are_read_as_their_signatures_say` が見る。同じ型を番地と
  番地でない値の両方に使わない。
- x64 の DLL だけが export する関数 (`GetWindowLongPtrW` など) は `wide 処理` と書く (user32 は `row!(User32, "名前", wide 処理)`)。
  32 ビットのプログラムの import と GetProcAddress には出ない。32 ビットの関数と同じ処理は、幅を引数で受ける一つの関数にする
  (`sake-user32` の `longs`)。
- `Va` で受ける引数は、4 GiB から先の番地で呼び出しを名前を付けて止める (切り詰めない)。そういう番地にも答える関数は `Ptr` で受ける。
- ハンドルを書き戻す引数は `HandleOut`、番地や大きさを書き戻す引数は `WordOut` で受ける (x64 では 8 バイト)。書くバイトは
  `encoded(値)` でしか作れない。成功と失敗で何を書くかは 32 ビットと同じになるので、違う関数は x64 で測ってから移す (ゲスト `x64outs`)。
- SECURITY_ATTRIBUTES のように幅で形が変わる構造体を指す引数は、欄の場所を持つ型 (`SecurityIn`) で受ける。
- 番地は `sake::guest::Ptr`、SIZE_T は `sake::win::portable::SizeT` で受ける (ゲストの 4 GiB の空間で数える大きさは `ByteSize`、CPU のマスクは `AffinityMask`)。`Ptr` を 32 ビットの番地にする口は `Ptr::near` だけで、
  4 GiB から先の番地は `None` になる。そのときの答えを処理の関数に書く (切り詰めた番地は作れない)。
- LONG_PTR は `LongPtr` で受ける。HWND・番号・LONG は下の 32 ビットだけを読む。合う型が無ければ、その型に `Portable` を実装する。一つのスロットから値が決まる型だけに実装する。小数と 64 ビットの整数は
  32 ビットで二語になるので、呼び出し規約が引数ごとの形を知るようにしてから足す。
- 処理の関数の答えは、x64 へは EDX:EAX が RAX になる。番地やハンドルのようにポインタの幅の値を返す関数は、`Reply::Return` でなく
  64 ビットの答えを返す。
- 移した関数は、`crates/sake-windows/tests/shelf.rs` の `every_portable_function_is_called_by_an_x64_guest` の挙げる x64 のゲストから呼び、
  実機の記録と比べる。

## 整数の幅

変換は `sake-num` の言葉で書く。失敗を `unwrap_or(0)` などで読み替えない。

| 値 | 書き方 |
| --- | --- |
| いつも収まる | `From`・`host_len`・`len64` |
| 範囲の端で止めるのが正しい | `Clamped::clamped` |
| 収まらなければ呼ぶ側が拒む | `T::try_from(..)?`・`len32` |

## 値が無いとき

`unwrap_or(0)` は、無いのが正しい所でも、起きてはならない所でも同じに見える。代わりの値は、無い理由と一緒に書く。

```rust
bytes.get(at).copied().absent(Absent::PastEnd, 0)
```

| 無い理由 (`sake_num::Absent`) | 使う所 |
| --- | --- |
| `Omitted` | 呼ぶ側が省いた引数 |
| `Unset` | まだ誰も設定していない状態。値は最初の状態 |
| `PastEnd` | 並びの終わりより後ろ。値は、そこにあると決めた値 |
| `Empty` | 空の並びの最大・最小・先頭・末尾 |
| `NotFound` | 探した区切り・接尾辞・表の行が無い。値は、無いときの答え |
| `Declined` | 先に試した方法が受け持たない。値は、次の方法の答え |
| `OutOfRange` | 値が表せる範囲の外 (数でない浮動小数、収まらない大きさ) のときの答えを決めてある |
| `DividedByZero` | 割る数が 0 のときの答えを決めてある割り算 |
| `Windows("NAME")` | Windows がその値を返す。NAME は確かめた記録 (`guest/NAME.golden`) |

- 合う理由が無い所は、代わりの値を選んではいけない所である。誤りとして `?` で返すか、無いことが起こらない形 (長さの決まった配列、
  必ずある欄) に直す。
- `Result` の失敗を値に替えるときは、どの失敗をどの値にするかを `match` に書く (`Err(ParseIntError { .. }) => 0`)。`.ok()` で捨ててから
  理由を書かない。
- 0 になりえない数では、定数か `NonZero` (`sake_num::AtLeastOne`) で割る。ずらす幅は `unbounded_shl`・`unbounded_shr` で書く。
- `unwrap_or`・`unwrap_or_default`・`unwrap_or_else`・`map_or`・`map_or_else` は、配る wasm に入る crate では使わない
  (`sake-lint` の `absent-reasons`)。移し終えていない crate は `architecture.toml` の `unexplained` に残りの数を持ち、増やせない。
  その行を消して `sake-lint` を動かすと、残りの所が並ぶ。

## 引数の取り違え

`f(width: u32, height: u32)` は `f(height, width)` と呼んでもコンパイルが通る。`pub fn` は、同じ基本の型 (`u32`・`usize`・`bool` など)
の引数を二つ以上取らない。

| 渡すもの | 型 |
| --- | --- |
| 幅と高さ | `sake_geom::Size { width, height }` |
| 横と縦の位置・動かす量 | `sake_geom::Point { x, y }` |
| 始まりと長さ | `sake_geom::Span { start, len }` |
| 始まりと終わり | `Range` (`start..end`) |
| 四辺 | `sake_geom::Rect { left, top, right, bottom }` |
| 印・種類・番号 | 意味ごとの列挙か、一つの欄の構造体 (`sake::win::args` の引数の型など) |
| 関数に固有の組 | 名前の付いた欄の構造体 |

- 組 `(u32, u32)` と、要素に名前を付けて受ける配列 `[width, height]: [u32; 2]` も、呼ぶ側が順だけで書くので同じに数える。
- 配る wasm に入る crate と、どこからもまだ使われていない部品の crate の `pub fn` と `pub trait` の関数を、`sake-lint` の `swappable-arguments` が見る。直し終えていない crate は `architecture.toml` の
  `swappable` に残りの数を持ち、増やせない。その行を消して `sake-lint` を動かすと、残りの所が並ぶ。

## 真偽値の引数

`draw(path, true)` は、何が真なのかを呼ぶ側から読めない。別の関数が逆の意味で受けていても、コンパイルが通る。塗り方の真偽値は、ある所では
「重なりを数える」、別の所では「交互に塗る」が真で、同じ計算の写しが五つできていた。

- 二択の意味を持つ値は、両方に名前のある列挙で受ける。`pub fn` の引数・構造体の欄・答えのどれでも同じ。
- `bool` のままでよいのは、問いの答え (`is_empty()`) と、名前と値を一緒に書く欄 (`visible: true`) で、他の所の真偽値と混ざらないもの。
- 一緒に変わる真偽値の欄が三つ以上になったら、状態の列挙に直す。ありえない組み合わせを書けなくする。
- `Option<Option<T>>` は、外と内の無さの違いが読めない。訳に名前のある型を付けて `Result<Option<T>, NotDevice>` か列挙で返す (clippy の `option_option` が、`pub` の関数でも指す)。

## 既にある型を使う

同じ意味の型が crate ごとにあると、境ごとに読み替えが要り、読み替えの誤りが入る。

| 意味 | 型 |
| --- | --- |
| 番地の幅 (32 ビットか 64 ビット) | `sake_winapi::word::Word` |
| A の関数か W の関数か | `sake_winapi::encoding::Encoding` |
| 大きさ・位置・範囲・四辺 | `sake_geom` の `Size`・`Point`・`Span`・`Rect` |
| 図形の塗り方 (交互か、回った数か) | `sake_geom::FillRule` |
| 無いときの理由 | `sake_num::Absent` |
| 待つ頼みと解け方 | `sake_winapi::wait` の `Wait`・`Woken` |

- 型も計算も、書く前に意味の近い言葉で `crates/` を探す。二つ以上の crate が使うものは、それらの下の crate に一つだけ置く。
- 名前が同じでも意味が違うものは一つにしない。意味が同じで名前が違うものは一つにする。

## 関数の長さ

- 一つの関数は一つの仕事をする。引数と状態を確かめる、何をするか決める、結果を書き戻す、の段が一つの関数で 100 行に近づいたら、段ごとに分ける。
  確かめた結果は型にして次の段へ渡す。同じ検査を後の段で繰り返さない。
- 列挙子ごとに枝が長い `match` は、枝の中身を名前の付いた関数に出す。`match` は行き先の一覧として読めるようにする。
- 命令の復号や表のように、一行ずつの枝が並ぶだけの関数は長くてよい。

## 手をまたぐ値

`Operation` の続きには、次の手が要る結果だけを持つ。元のバイトを持って手ごとに読み直すと、同じ復号や構文の読み取りを手の数だけ払う
(GDI+ の絵の読み込みは、一枚を三回まで復号していた)。読んだ結果の型に `Save` を付け、大きければ `Box` に入れて渡す。

## DLL を足す

1. 分野の合う DLL の crate (`crates/sake-<分野>/src/<DLL>/`。無ければ新しい crate) に、状態の型と関数の表 `TABLES` (長さの無い切れ端) を置き、`leaf!` で定める。
2. `crates/sake/src/win/dlls.rs` の `leaf` に名前を、`crates/sake-windows/src/leaves.rs` に状態と表を足す。

状態は、プロセスごとに持つ `own` か、全てのプロセスで一つの `shared` のどちらかに書く。他の DLL の状態で動くものは `borrowing` に書く。
ウィンドウや DC に触れる DLL は、`leaf!` の `over` に下の状態 (`Desk` か `Gdi`) を書き、`ctx.under()` で借りる。依存の向きは
`sake` (kernel32 と実行統括) から上への一方だけで、`sake` は user32 と gdi32 の型を知らない。

kernel32 の関数は、実行の土台 (`sake`) も呼ぶものだけを `sake` に置き、他は `sake-kernel32` に置く。状態の型は `sake` の `Kernel32` の一つで、
`leaf!` の表が本体の表に足される。関数を足すときは、土台が呼ばない限り `sake-kernel32` へ書く。
ole32 も同じで、関数は `sake-ole32`、状態の型は `sake::win::ole32` にある。土台が ole32 を呼ぶのは、`leaf!` の `hooks` に置いた続きの関数だけである。

kernel32 と ole32 の関数は、`needs.rs` から `f(&mut ctx.base(), ..)` と呼ぶ。プロセスのヒープ (`ctx.heap_alloc` など) と
ページ (`ctx.pages`・`ctx.free_pages`) は文脈が貸すので、DLL ごとに包み直さない。自分で取ったブロックは `ctx.heap_return` で返し、
ゲストの渡した番地は `ctx.heap_free` で返して、ブロックでなかったときの答えを決める。

実装した API の一覧は、この表そのものだけである。別の台帳は持たない。

## 計算と副作用

- 判断と計算は、値を受けて値を返す関数に書く。ファイル・時計・画面・プロセスに触れるのは外側だけにし、`sake::host` の trait で渡す。
- 状態の要らない計算は、`sake` の下の crate (`sake-raster`・`sake-font`・`sake-shader` など) に置く。`sake` を作り直さずに試験できる。

## 処理の関数を書く

DLL の crate `sake-X` の処理の関数と状態の型は、`sake` に依存しない crate `sake-X-core` に置く。関数は、状態の借用と引数を受けて答えを返す。引数・
エラー・答え・ゲストのメモリの口の型は `sake-winapi` にある。`sake-X` に残すのは、表の行と、文脈 (`Ctx`) から要る状態を借りる関数 (ビュー) だけである。
複数の DLL が使う計算は、分野の crate (`sake-raster` など) に置く。

一度で済む関数は、ただの関数で書く。

```rust
pub fn get_caret_blink_time(state: Carets<'_>, (): ()) -> Result<Answer, Halt>
api!(User32, "GetCaretBlinkTime", pure(carets) get_caret_blink_time)
```

途中で止まる関数 (ゲストの手続きを呼ぶ、待つ) は、`Operation` を実装した型で書く。頼みを `Step::Ask(頼み, 続き)` で返し、済んだら `resume` が続きと答えを
受ける。例は `sake_user32_core::flash::calls` と `sake-user32` の `flash.rs`、待つ関数は `sake_kernel32_core::wait::calls` と `sake-kernel32` の `wait.rs`。

```rust
api!(User32, "FlashWindow", step(flasher) FlashWindow)
```

| もの | 書き方 |
| --- | --- |
| 答え | `Answer::new(値)`、最後のエラーを変えるなら `Answer::fail(エラー, 値)` |
| 答えずに止まる訳 | `Halt`。触れられない番地は `?` で上へ渡すと、呼んだ位置の access violation になる。関数の答えにするなら `or_fault()?` で分ける。扱わない使い方は `Halt::Refused(列挙子)` で、関数の名前は表の行が付ける |
| ゲストのメモリ | ビューの `Guest` で読み書きする。書いた順に起こり、触れられない所で止まる |
| 状態 | 関数が要る部分だけを並べた構造体で借りる。部分の型は欄を閉じ、変えるのは操作の関数だけにする。DLL の状態の全体は渡さない |
| 別の DLL の状態 | 持ち主の DLL の core の型を、欄を閉じたまま借りる。向きは DLL の依存と同じで一方向 (`sake-user32-core` は `sake-gdi32-core` の `WindowSurfaces` を借り、逆は無い)。写しを持って後で合わせることはしない |
| ホストへ見せるもの | 見せる先を値で受ける (`sake_host::screen::Viewer`: 今の時刻と出力の並び)。`Env` は渡さない |
| 続き | 一手ごとに状態を借り直す。手続きは何でも変えられるので、手をまたぐ値は続きに書く。続きは `Save` を持つ値で、参照を持てない |
| 頼み | 済んだときに受け取る型を、頼みの型が決める (`Ask::Reply`)。運び方は `sake::win::step::Carry` に、頼みごとに一度だけ書く。その場で済んだ頼みは `Carried::Now` で返すと、続きを積まずに `resume` へ進む |
| ゲストの関数の番地を呼ぶ | `sake_winapi::invoke::Invoke` を頼み、戻り値と渡した中身の読み戻しを `Returned` で受ける |
| 呼び出し元が引数を捨てる関数 | 行を `api!(Dll, "名前", cdecl step(ビュー) 型)` と書く (32 ビットだけ) |
| 待つ | `sake_winapi::wait::Wait` を頼み、解け方 `Woken` を受ける。積まれた手続きを呼ぶのも期限を数えるのも頼みを運ぶ側で、関数は取ったものの後始末と答えだけを決める |
| ファイル全体を読む | `sake_winfiles::whole::ReadWhole` を頼み、中身か読めない訳 `Unread` を受ける。名前から道筋は `sake_winfiles::path::reading::read_path` で作る。読む間の続きも、読み終えたファイルを閉じるのも頼みを運ぶ側で、DLL は `Reads` の定めを持たない |
| ファイルを読み直して書き換える | `sake_winfiles::rework::Rework` を頼み、開く・読む・書く・閉じるの順は core が決める |
| 一手の間に、自分の状態と下の DLL の状態とヒープを代わるがわる使う | 要る操作だけを並べた trait を core に置き、処理は `&mut dyn` で受ける。DLL は文脈を包んだ自分の型に実装し、行を `api!(Dll, "名前", pure(mut ビュー) 関数)`、途中で止まるなら `step(mut ビュー) 型` と書く (例は `sake_usp10_calls::Uniscribe` と `sake-display` の `usp10.rs`)。試験は小さな模型を渡す |
| 後始末 (返すメモリ・下げる参照) | 値で返し、`#[must_use]` を付ける (`lives::Cleanup`) |

まだこの形でない関数は、触るときにこの形へ書き直す。動きは変えず、元のゲストの試験がそのまま通ることを確かめる。

### 試験

試験は `<module>/tests.rs` に置き、`proptest` の性質 (PBT) を先に書く。実装の式を写しても誤りは見つからないので、次のどれかと比べる。

| 比べる相手 | 向くもの | 例 |
| --- | --- | --- |
| 遅くても明らかな数え方 (画素や番号を一つずつ見る、広い整数で計算する) | 範囲・配置・添字 | `layout/tests.rs`・`view/tests.rs` (`sake-d3d11-core`) |
| 小さなモデルに、乱数で作った呼び出しの列を同じ順に当てたもの | 参照の数・状態の記録・待ち行列 | `common/lives/tests.rs`・`d3d9/block/tests.rs` (`sake-d3d9-core`) |
| 入力を組み立てた元の値 | 読み取り (組み立てて読むと元に戻る。切れた入力や乱れた入力でも止まらない) | `dxbc/tests.rs` (`sake-d3d11-core`) |
| Windows の実機の記録 | どの値を拒むか、番号の表 | `guest/*.golden` とゲストの試験 |

- 入力は、受ける値・境の値・整数の端が混ざるように作る。一様な乱数だけでは、ほとんどが最初の検査で拒まれる。
- 件数は 500 に留める。PR を出す前に一度だけ `--release` で 15 万件まで増やして走らせる。見つかった反例は、固定した入力の試験として残す。
- 比べ方・定数・境の判定をわざと一つずつ壊し、試験が落ちることを確かめる。落ちなければ試験を足す。
- 試験のゲストのメモリは `Guest::sole(&mut memory)` で作る。プロセスの番号が要る試験だけ `ProcessId` を自分で書く。
- 試験のメモリの模型は `sake_winapi::guest::Cells`。広い範囲は `Cells::filled(範囲, バイト)` で作る。一つずつのバイトの `BTreeMap` は、性質の試験の一回ごとに作ると遅い。
- 全ての入力で成り立つ短い計算は、Kani の証明にもする。
- 状態のある DLL は、それを使うゲストの名前を `crates/sake/tests/dst.rs` の `subjects!` に足す。保存に書き落とした状態と、失敗を差し込んだときの
  panic がそこで見つかる ([dst.md](dst.md))。
- 規則の組み合わせが多い API は、決まった種の乱数で呼び出しの列を作るゲストを実機で動かし、その記録と比べる
  ([sequence.md](sequence.md))。

### 後戻りさせない

`sake` に依存しない crate は `Ctx` もゲストのメモリも名指せないので、そこに置いた計算が純粋なことは crate の境界が保証する。境界で防げない
ものを `sake-lint` が数え、`architecture.toml` の crate ごとの数を上限にする。上限に余りは無いので、一つ足しても落ちる。新しい crate は 0。

| 規則と上限の欄 | 数えるもの | 減らし方 |
| --- | --- | --- |
| `shell-calculations`・`calculations` | `sake` に (間を挟んででも) 依存する crate の関数の中の算術とビット演算 | 計算を `sake-X-core` か分野の crate の関数に移し、値を渡して呼ぶ |
| `unproven-calculations`・`unproven` | `sake` に依存しない crate の `pub fn` のうち、分岐か計算をするのに、その crate の `proptest` の性質も Kani の証明も名指しせず、答えを Flux の篩型 (`-> Page[addr / 4096]`) で絞ってもいないもの | 性質か証明を足す。crate の外から呼ばないなら `pub` を外す |
| `flux-trusted`・`trusted` (どの crate も) | Flux の検査を外す印 `flux_rs::trusted`・`trusted_impl` | Flux が読める形に書き直す: 輪は `for`、`match` の番人 (`if`) は前に出す、`Some(x) = &mut a.b` は `.map` で受ける、終わりの値は輪の後で返す |

- 数えない計算: 決まった数だけ進める `at.wrapping_add(4)` (欄の番地と数え上げ)、印を見る `style & WS_CHILD != 0`、印を合わせる `A | B`、定数の宣言。
- 名指しは、性質と証明の本体と、そこから呼ぶ試験の側の関数の中で、関数の名前を探す。決まった入力を並べるだけの試験は数えない。全ての値を回す試験は
  Kani の証明か `proptest` にする。
- `Ctx` を受け取る関数の数は数えない。API の入り口は `Ctx` を受け取るのが正しく、API を足すたびに増えるので、計算が混ざっているかを表さない。
- 上限は上げない。自分の PR で減らした分だけ数を下げ、0 になったら行を消す。行を消して `sake-lint` を動かすと、残りの所が並ぶ。
- 中身を変えていない crate の上限は下げない (CI が落とす)。今の数に詰めると、同じ時に入る PR と重なって main が上限を超える。

### crate を足す

`sake-d3d11-core` の `Cargo.toml` と `lib.rs` を手本にし、次に足す。

- ルートの `Cargo.toml` の `workspace.dependencies` と、`architecture.toml` の表。どちらも末尾でなく名前の順の所に足す (sake-lint が順を照らす)
- 使う crate の `architecture.toml` の `dependencies`
- `fuzz` と `checks/*` の `Cargo.lock`

`members` は `crates/*`、変異試験は全ての crate が対象なので、直さない。変異させない crate (試験や開発の道具) だけ `.cargo/mutants.toml` の
`exclude_globs` に一行足す。

最初の切り出しの例: Direct3D 9 は [PR 649](https://github.com/a-kaibu/sake/pull/649)、Direct3D 11 は [PR 693](https://github.com/a-kaibu/sake/pull/693)。
参照の数と後始末は [PR 667](https://github.com/a-kaibu/sake/pull/667)。

## マージ

PR の CI は、push した時点の main と合わせた所を確かめる。その後で main に入った変更とは合わせていないので、それぞれ緑の PR が重なって main を
壊すことがある (#778 と #937 はコンパイル、#884 と #894 は lint)。マージの直前に最新の main を手元で合わせ、次の二つを通す。

```sh
git fetch origin main && git merge --no-edit origin/main
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p sake-lint
```

合流のたびに、main のコンパイルと clippy を `main build` の workflow が確かめる (runner を得たときの main の先端)。壊れていれば、ラベル `main-build` の Issue が開き、直ると閉じる。
main が壊れていたら、まずこの Issue を見る。Issue があれば知らせない。直す担当は、Issue に初めに「直す: (名前かスレッドの題)」とコメントした
人で、壊した PR の持ち主が書く。

## 一つのファイルの長さ

Rust と JavaScript のソースは、試験・証明・表も含めて一つ 300 行まで。もう超えているファイルは、変える前の行数より増やせない。PR の CI
(`sake-ci scope`) が、分かれ目のコミットの同じファイルと比べて落とす。上限の台帳は無く、除く仕組みも無い。手元では、コミットしてから
`cargo run -q -p sake-ci -- lines origin/main` で確かめる。

- 分けるのは役割の境: 一つの型とその操作、一つの API の一族、読む側と書く側など。中身の分かる名前を付け、番号や `part` で区切らない。
  行を一行に詰めて収めない。
- 試験と証明は、確かめる相手のモジュールと一緒に分けて、その隣の `tests.rs`・`proofs.rs` に置く。
- 長いデータの表は、`.tsv` などのデータのファイルに置いてビルドで読む。
- 超えているファイルへ足すときは、足す役割を新しいモジュールに置くか、先に一つ切り出して同じ PR で減らす。
- 別の道や crate へ動かしただけのファイルは、元の行数を上限にする。

## 規則 (sake-lint)

`cargo run -q --locked --profile test -p sake-lint` で全てを照らす。規則の一覧は `crates/sake-lint/src/lib.rs` の `RULES` にある。

足す前に、型・API の形・crate の分け方で防げないか、試験で確かめられないかを順に考える。一つの誤りの跡や、特定のファイルの書き方を見張る規則は
足さない。足した規則には、違反を見つけることの自己試験を付ける。

## 道具

シェル・Python・PowerShell のファイルは置かない。CI の手順は、一つの命令を呼ぶだけにする。

| 仕事 | 道具 |
| --- | --- |
| 変更に関わる試験・証明・篩型の検査、性能のゲート、配るファイル | `sake-ci` (`crates/sake-ci`) |
| ゲストを Windows の実機と sake で動かして記録と照らす | `native-guest` (`crates/sake-guestbuild`) |
| 体験版を取る・動かす・記録を撮る | `sake-trials` (`crates/sake-trials`) |
| 他の実装や公式のモデルとの比較 | `checks/` の各 crate。比べる相手は、固定した版を自分で取ってくる |

使い方は、引数なしで動かすと出る。JavaScript は、Node で動くホストとその計測 (`node/`) だけにある。
