# コードの書き方

誤りは、型・可視性・crate の境で書けなくする。書けてしまうものは試験で確かめる。どちらもできない約束だけを `sake-lint` に置く。
各部が何を持つかは [architecture.md](architecture.md) にある。

## API の引数

- 処理の関数は、生の `u32`・`i32` を引数に取れない。`FromArg` を実装した型だけが表の行に書ける (`crates/sake/src/win/args.rs`)。
- 文字列は `TextIn<Ansi>`・`TextOut<Wide>` のように、読むか書くかと文字の幅を型に持つ。番地・ハンドル・大きさ・旗も、使い方ごとの型にする。
- 合う型が無ければ、`word_args!` に一行を足す。意味の違う値を、形が同じというだけで同じ型にしない。
- 符号のある値は `i32` の側、無い値は `u32` の側に足す。途中で変えると、負の数の扱いが黙って変わる。
- 型は境 (API の引数、crate の外へ出す関数と欄) で使う。関数の中の計算は、数のままでよい。

## 整数の幅

変換は `sake-num` の言葉で書く。失敗を `unwrap_or(0)` などで読み替えない。

| 値 | 書き方 |
| --- | --- |
| いつも収まる | `From`・`host_len`・`len64` |
| 範囲の端で止めるのが正しい | `Clamped::clamped` |
| 収まらなければ呼ぶ側が拒む | `T::try_from(..)?`・`len32` |

## DLL を足す

1. 分野の合う DLL の crate (`crates/sake-<分野>/src/<DLL>/`。無ければ新しい crate) に、状態の型と関数の表 `TABLES` (長さの無い切れ端) を置き、`leaf!` で定める。
2. `crates/sake/src/win/dlls.rs` の `leaf` に名前を、`crates/sake-windows/src/leaves.rs` に状態と表を足す。

状態は、プロセスごとに持つ `own` か、全てのプロセスで一つの `shared` のどちらかに書く。他の DLL の状態で動くものは `borrowing` に書く。
ウィンドウや DC に触れる DLL は、`leaf!` の `over` に下の状態 (`Desk` か `Gdi`) を書き、`ctx.under()` で借りる。依存の向きは
`sake` (kernel32 と実行統括) から上への一方だけで、`sake` は user32 と gdi32 の型を知らない。

実装した API の一覧は、この表そのものだけである。別の台帳は持たない。

## 計算と副作用

- 判断と計算は、値を受けて値を返す関数に書く。ファイル・時計・画面・プロセスに触れるのは外側だけにし、`sake::host` の trait で渡す。
- 状態の要らない計算は、`sake` の下の crate (`sake-raster`・`sake-font`・`sake-shader` など) に置く。`sake` を作り直さずに試験できる。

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
