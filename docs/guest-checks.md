# 実機の記録とゲストの照合

リポジトリの頂で動かす。まず次の二つで、ゲストをビルドせずに、記録の不足と照合する試験の選び漏れを切り分けられる。

```sh
cargo test --locked -p sake-guestbuild --test records -- --nocapture
cargo test --locked -p sake-ci --test fixtures
```

前者は Windows の登録・記録・資源、macOS の出力と終了コードの組、Linux の C の源と作る ELF の一覧を点検する。後者は実際のファイルを使い、共有画像だけを変えた場合を含め、変更ごとに CI がどの照合を選ぶか確かめる。実機を動かした結果は、下の手順で別に確かめる。

## Windows

LLVM の道具が PATH に無ければ、`SAKE_LLVM_BIN` にそのディレクトリを設定する。Windows で一件だけ動かすには、`guest/guests.toml` の `golden = true` の名前を渡す。

```sh
cargo run -q --locked -p sake-guestbuild --bin native-guest -- windows headless
```

実行結果は `target/windows-headless.txt` と `.err` に残る。記録は `guest/headless.golden`、標準エラーがあるものは同名の `.stderr`、終了コードは一覧の `exit`（既定は 42）を使う。CI の Windows に固有の差を確かめるときだけ `windows windows-2025 headless` を渡す。

同じ記録を偽のホストで確かめる。専用の試験を持つ `own = true` では `tests`（既定はゲスト名）が試験の名前になる。それ以外の例も併記する。

```sh
cargo test --locked -p sake --test headless the_default_host_matches_windows
cargo test --locked -p sake --test guests loadbitmap::the_default_host_matches_windows
```

実ホストは `cargo build --locked --release -p sake-cli` と `cargo run -q --locked -p sake-ci -- fonts` で実行ファイルとフォントを用意し、上の `windows headless` を `sake headless` に替える。結果は `target/sake-headless.txt` と `.err` に残る。

画像などは `guest/` 直下の `.rc` に `番号 種類 "ディレクトリ/名前.拡張子"` の形で書く。別のゲストの `.rc` を `#include "名前.rc"` で取り込む場合も、共有の画像だけが変われば使うゲストを作り直す。作り直しの試験は `cargo test --locked -p sake-guestbuild --test kept a_shared_resource` で動かせる。

全件を動かすときは `windows ALL` を使う。親が登録一覧を検査し、実行順に合わせてファイルを置く。各ゲストは独立した子プロセスで起動する。実行ファイルが既定名で引数も標準入力の指定もなければ、子は親が置いたファイルを名前だけで起動する。別名・引数・標準入力の指定がある場合と、単独の `guest` コマンドでは、子も一覧を読む。親から起動したときは、いずれも親が出力と終了コードを照合する。

### Windows 2025 で同じプログラムから二通りの記録を得たとき

`two_ways` は `windows windows-2025` でだけ使う。共通の `.golden` か、それに `guest/windows-2025/<名前>.diff` を当てた記録のどちらか一方に全体が一致することを確かめる。二つの記録から行を取り混ぜた結果は通さない。実ホストと偽ホストは引き続き共通の記録と照合する。

[変更前の夜間実行](https://github.com/a-kaibu/sake/actions/runs/52626878954/job/162856010813)、
[子の起動を変える前](https://github.com/a-kaibu/sake/actions/runs/52639591297/job/162898341227)、
[変えた後](https://github.com/a-kaibu/sake/actions/runs/52647896764/job/162926037132) の Windows で次を観測した。

- `rawmsg` は3回とも共通の記録と全バイトが一致した。既存の差分はマウスの移動で通常のメッセージが届かなかった回で、キューの状態とメッセージの有無を一緒に照合する。
- `radio` は夜間実行では共通の記録と一致し、その後の2回で518行目の WM_CTLCOLORSTATIC に入った時の最終エラーだけが1234から0に変わった。

`d3d1dev` は行列を二つ作り、先頭だけ削除してから三つ目を作る。[変更前の夜間実行](https://github.com/a-kaibu/sake/actions/runs/52626878954/job/162856010813) と
分割後の [初回](https://github.com/a-kaibu/sake/actions/runs/52663713998/job/162978441640)・[再実行](https://github.com/a-kaibu/sake/actions/runs/52663713998/job/162986983658) では、
三つ目に削除済みのハンドルが再び割り当てられた。[全件を順に動かした回](https://github.com/a-kaibu/sake/actions/runs/52654048811/job/162946323543) は再利用しなかった。
差は18行目の `first` の一桁だけ。使用中の二つ目は再利用しないこと、三つ目の初期値が単位行列であること、二つ目の値を保持することをどちらの出力でも照合する。

### 絶対の状態が実行ごとに違うとき

`richja` のキャレットが点いているかは、点滅の始まった時刻で決まり、同じ Windows でも実行ごとに違う。状態そのものではなく、点滅のメッセージが届くまで変わらないか（`kept`）と、
配る前と後で変わったか（`flipped`）を書く。以前の二つの記録は8つの点灯状態がすべて逆で、この書き方ではどちらも同じになる。
[点滅の途中で状態が入れ替わった回](https://github.com/a-kaibu/sake/actions/runs/52725487743/job/163182020830) は、メッセージを覗いてから番号を絞らずに取り出す間に届いた点滅を、
ゲストが書かずに配れたためと読める。待つ間は、覗いたのと同じ番号のメッセージだけを取り出す。

## macOS

`guest/mac/golden/` は kikizake の `mac/objc/golden/` の写し。同じ実行の `.stdout`（空でも残す）と `.exit`（十進の終了コード、SIGABRT なら 134）を組で扱う。Objective-C の例は clang と ld64.lld で作って sake 上で照合する。

```sh
cargo test --locked -p sake-mac --test messaging messages_run_as_the_methods_say
```

静的リンクした Mach-O の記録は別に `crates/sake-macho/tests/macos/` の `loads.txt` と `answers.txt` にある。

## Linux

x86-64 の Linux で 32 ビット実行と `setarch i386 -R` が使える環境では、同じ ELF を Linux と sake の参照実行器・翻訳した実行器で動かし、標準出力、標準エラー、終わり方を比べる。

```sh
cargo test --locked -p sake-linux --test native cat_copies_like_linux
```

C のゲストを増やすときは `crates/sake-guestbuild/src/linux.rs` に CPU と出力名を加える。Rust のゲストも含めて走らせるには、その機械に合う組を使う。

```sh
# x86-64
rustup target add i686-unknown-linux-musl
cargo test --locked -p sake-linux --test native --test files
# arm64
rustup target add aarch64-unknown-linux-musl
cargo test --locked -p sake-linux --test arm64 --test files
```

## Node の V8 で切り分ける

Node と `wasm32-unknown-unknown` が必要。Windows は headless、macOS は上の Mach-O の記録（対応外の四つは止まる理由）、Linux は参照実行器の結果と照合する。

```sh
cargo test --locked -p sake-node --test node the_node_host_matches_windows_with_v8_compiled_blocks
cargo test --locked -p sake-node --test mac every_mac_program_on_node_ends_as_on_macos
cargo test --locked -p sake-node --test linux every_linux_program_on_node_ends_as_the_reference
```

記録に差が出たら、実機の OS の版・CPU・言語設定と、使った入力・コマンド・終了コードを残し、同じ条件で再度測る。出力は改行や空のファイルも含め、実機で得たバイト列を保存する。これらの照合コマンドが記録を上書きすることはない。
