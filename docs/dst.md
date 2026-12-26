# 決定的シミュレーション試験 (DST)

種から一つの世界を決め、ゲストをその中で動かす。同じ種はいつも同じ世界になるので、落ちた種だけで再現できる。

| crate | 中身 | ゲストの試験 |
| --- | --- | --- |
| `crates/sake-dst` | 骨組み: 世界の口 (`World`)、破った世界を小さくする `explore`、確かめる種 (`seeds`) | |
| `crates/sake-dst-windows` | Windows の世界。失敗と遅れを差し込む台本は偽のホスト (`sake_host_fake::Script`) | `crates/sake/tests/dst.rs` |
| `crates/sake-dst-unix` | Linux と Mac の世界 (OS を知らない) | `crates/sake-linux/tests/dst.rs`、`crates/sake-mac/tests/dst.rs` |

## Windows の世界が決めるもの

| もの | 指定 (`Plan`) |
| --- | --- |
| 時計 | 命令一つの時間、壁時計の始まり |
| 予定の順 | 一度に実行する命令の数 (`quantum`)、転送ごとの遅れ、分けて終える大きさ、重複した通知、取消の無視 |
| ホストの失敗 | 開く・作る・移す・並べる・転送・コンソールの、何回目の呼び出しを、どの失敗にするか |
| 不足 | メモリの実体の数と合計、待てる物、スレッド、I/O 要求の上限 |
| 保存 | 何命令ごとに実行の全体を保存して開き直すか |
| 停止 | 命令の数でホストが実行を断る |
| 利用者の操作 | 移動、ボタン、ホイール、キー、文字、フォーカス、IME、窓を戻す求め |

操作は本物のホストが届けうるものだけを作る (`crates/sake-dst-windows/src/input.rs`)。届く時刻はどの命令の間にもなり、同じ時刻にまとめて
届くこともある。移動は間引かれ、押したキーは繰り返し、フォーカスを失っている間の離しは届かない。

## Windows で確かめる性質

1. panic しない。
2. 同じ世界なら、終わり方もホストから見える全て (`Seen`) も同じ。
3. 保存して開き直しても同じ。画面だけは、通しの実行の様子を順に全て含めばよい (保存の時にまだ見せていなかった画素は、開いた時に見せる)。
4. 終わった後に、ホストのファイルを開いたままにしない。

性質が破れたら、指定から失敗や遅れを一つずつ外して、破れが残る限り小さくし、種と一緒に出す。

## 使い方

golden のあるゲストは、`crates/sake/tests/dst_all.rs` が毎朝全て確かめる (一つにつき 4 種、日ごとに違う種。PR では 64 本に一本)。何も書かなくてよい。
既定の世界で 200 万命令を超える重いゲストは飛ばす。

```sh
SAKE_DST_EVERY=1 cargo test --release -p sake --test dst_all -- --nocapture          # 全てのゲスト
SAKE_DST_GUESTS=window SAKE_DST_SEED=38 cargo test --release -p sake --test dst_all  # 落ちた種を再現する
```

PR でも確かめたいゲストと重いゲストは、`crates/sake/tests/dst.rs` の `subjects!` に `guest/guests.toml` の名前を一つ書く。ファイルを読むゲストは、`holds` に中身を渡す
(`headless` の試験が例)。自分の試験から直接使うときは次のようにする。

```rust,ignore
use sake_dst_windows::{Subject, explore};

let subject = Subject { files: &[("data.txt", DATA)], ..Subject::new(EXE) };
explore::<sake_windows::All>(&subject, 0..6).map_err(|failure| failure.to_string())
```

```sh
cargo test -p sake --test dst                                   # PR と同じ少ない種
SAKE_DST_SEEDS=1000 SAKE_DST_SECONDS=30 cargo test --release -p sake --test dst   # 毎朝の CI と同じ (一つの試験は 30 秒まで)
SAKE_DST_SEED=38 cargo test -p sake --test dst iocp             # 落ちた種を再現する
```

状態のある DLL を足したり、状態の形を変えたりしたら、それを使うゲストを `subjects!` に足す (PR で確かめる)。保存に書き落とした状態は、性質 3 で見つかる。
ゲストの結果が世界に依るのは構わない (失敗した呼び出しをゲストが書き出すなど)。比べるのは、同じ世界の実行どうしだけである。

## Linux と Mac の世界

世界 (`sake_dst_unix::Plan`) が決めるもの:

| もの | 指定 |
| --- | --- |
| 時計 | 命令一つの時間、壁時計の始まり |
| 順番 | kome の一度の区切り (`quantum`)、Linux のプロセスの順番を替える命令の数 (`slice`) |
| 番地 | Mac の置き場所を選ばない実行ファイルのずれ (`slide`) |
| 標準入力 | 一度に届くバイト数、まだ届いていない間、途中で読めなくなる、乱数を作れない |
| 出力の失敗 | 何回目の書き込みが、ホストの失敗か、読み手の閉じ (SIGPIPE) になるか |
| ファイル | 何回目の書き換えが、空きの不足か失敗になるか |
| 不足 | kome のメモリの量と実体の数、対応づけ、待てる物、スレッド |
| 停止 | 命令の数でホストが実行を断る |

確かめる性質:

1. panic しない。
2. 同じ世界なら、終わり方、命令の数、時刻、出力、ファイルの全てが同じ。
3. 内部の状態の誤りや資源の漏れ (`Abort::Broken`) で止まらない。
4. 失敗と不足を除いた世界 (順番、入力の切れ方、番地は残る) の終わり方と出力は、初めの世界と同じ。時刻や順番を書き出すゲストは
   `Invariance::None` にする。

Linux のゲストを足すには、`crates/sake-linux/tests/dst.rs` の `guests!` に一行書く。`i386` か `arm64` の実行ファイル、引数か標準入力、
`Schedule` か `None` を指定する。失敗の無い世界で、終了かシグナルで終わるゲストにする (対応範囲の外で止まるゲストは、何も確かめない
ので落ちる)。

```rust,ignore
guests!(
    piped: i386(scene(linux::PROCESS, &[c"piped"]), Schedule),
    arm64_sort: arm64(fed(linux::arm64::SORT, LINES), Schedule),
);
```

Arm64 のゲストは `translated_guests!` にも足せる。同じ世界で翻訳した実行 (全てのブロックを翻訳する) と参照実行器を動かし、終わり方・命令の数・
時刻・出力・ファイルが同じことを確かめる (`sake_dst_unix::agree`)。世界が決める順番の区切りで、翻訳したブロックの途中でも実行が区切られる。

GUI アプリは、`sake agent` の命令の列で操作する一続き (ゲスト、X サーバー、命令の受け口) を同じ世界で確かめる
(`crates/sake-cli/src/agent/linux/dst.rs`)。エージェントの答える画面の木の並びを、終わり方として比べる。

```sh
cargo test -p sake-cli dst
```

Mac は `sake_testkit::mac::dynamic_files()` (kikizake の組 dynamic) の実行ファイルを全て動かすので、組に足せばここでも動く。

```sh
cargo test -p sake-linux -p sake-mac --test dst                                     # PR と同じ少ない種
SAKE_DST_SEEDS=1000 cargo test --release -p sake -p sake-linux -p sake-mac --test dst   # 毎朝の CI と同じ
SAKE_DST_SEED=1 cargo test -p sake-linux --test dst piped                           # 落ちた種を再現する
```
