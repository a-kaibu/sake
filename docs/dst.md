# 決定的シミュレーション試験 (DST)

種から一つの世界を決め、ゲストを偽のホストでその中で動かす。同じ種はいつも同じ世界になるので、落ちた種だけで再現できる。
道具は `crates/sake-dst`、失敗と遅れを差し込む台本は偽のホスト (`sake_host_fake::Script`)、試験は `crates/sake/tests/dst.rs` にある。

## 世界が決めるもの

| もの | 指定 (`Plan`) |
| --- | --- |
| 時計 | 命令一つの時間、壁時計の始まり |
| 予定の順 | 一度に実行する命令の数 (`quantum`)、転送ごとの遅れ、分けて終える大きさ、重複した通知、取消の無視 |
| ホストの失敗 | 開く・作る・移す・並べる・転送・コンソールの、何回目の呼び出しを、どの失敗にするか |
| 不足 | メモリの実体の数と合計、待てる物、スレッド、I/O 要求の上限 |
| 保存 | 何命令ごとに実行の全体を保存して開き直すか |
| 停止 | 命令の数でホストが実行を断る |

## 確かめる性質

1. panic しない。
2. 同じ世界なら、終わり方もホストから見える全て (`Seen`) も同じ。
3. 保存して開き直しても同じ。画面だけは、通しの実行の様子を順に全て含めばよい (保存の時にまだ見せていなかった画素は、開いた時に見せる)。
4. 終わった後に、ホストのファイルを開いたままにしない。

性質が破れたら、指定から失敗や遅れを一つずつ外して、破れが残る限り小さくし、種と一緒に出す。

## 使い方

ゲストを足すには、`crates/sake/tests/dst.rs` の `subjects!` に `guest/guests.toml` の名前を一つ書く。ファイルを読むゲストは、`holds` に中身を渡す
(`headless` の試験が例)。自分の試験から直接使うときは次のようにする。

```rust,ignore
use sake_dst::{Subject, explore};

let subject = Subject { files: &[("data.txt", DATA)], ..Subject::new(EXE) };
explore::<sake_windows::All>(&subject, 0..6).map_err(|failure| failure.to_string())
```

```sh
cargo test -p sake --test dst                                   # PR と同じ少ない種
SAKE_DST_SEEDS=1000 cargo test --release -p sake --test dst     # 毎朝の CI と同じ
SAKE_DST_SEED=38 cargo test -p sake --test dst iocp             # 落ちた種を再現する
```

状態のある DLL を足したり、状態の形を変えたりしたら、それを使うゲストを `subjects!` に足す。保存に書き落とした状態は、性質 3 で見つかる。
ゲストの結果が世界に依るのは構わない (失敗した呼び出しをゲストが書き出すなど)。比べるのは、同じ世界の実行どうしだけである。
