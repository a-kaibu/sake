# sake で作業する前に読む

ここにあるのは、どの変更でも守る決まりの要点と、このマシンでのビルドのやり方。決まりの詳しい書き方と例は [docs/conventions.md](docs/conventions.md)、
各部の持ち物は [docs/architecture.md](docs/architecture.md)、Windows 実機で測った API の規則は docs/measured/<DLL>.md に置く。

## 必ず守る決まり

コードを書く前に読み、PR を出す前にもう一度この一覧と自分の差分を照らす。

1. **判断と計算は純粋な関数に書く。** API の処理は `sake-X-core` に置き、行は `pure`・`step` で書く。`sake-X` に残すのは、表の行と、状態を借りるビューと、頼みを運ぶ所だけ。
   途中で止まる処理は `Operation` の一手ごとに分ける。まだこの形でない関数は、触るときに書き直す。
2. **意味を型で渡す。** 真偽値・番号・組をそのまま渡さない。幅は `Word`、文字種は `Encoding`、大きさは `Size`、位置は `Point`。呼ぶ側に裸の `true`・`false` が並ぶなら、
   名前の付いた二択の列挙にする。
3. **新しい型や計算を書く前に、同じものを探す。** `git grep -nE "(enum|struct) (Width|Size|Rule)"` のように意味の近い名前で `crates/` を探し、あれば使う。二つ目が要ると分かったら、
   下の crate へ移して一つにする。写して直さない。
4. **失敗を値に替えない。** 代わりの値には `Absent` の理由を付ける。理由が無ければ `?` で返す。扱わない使い方は `Halt::Refused` で名前を付けて止める。
5. **正しい動作を最後まで書く。** 動作を削ってコメントで断らない。
6. **一つのファイルは 300 行まで、一つの関数は一つの仕事。** 確かめる・決める・書き戻すが一続きで 100 行に近づいたら、段ごとの関数に分ける。行を一行に詰めて収めない。
7. **同じ重い仕事を繰り返さない。** 手をまたぐときは、元のバイトでなく、読み取った結果を続きに持つ。繰り返しの中で写しや確保をしない。
8. **試験は、実装と別の道で出した答えと比べる。** 遅い数え方・小さなモデル・実機の記録のどれか。純粋な `pub fn` には `proptest` の性質か Kani の証明を付ける。
9. **直した誤りは、もう書けなくする。** 型・可視性・crate の境、試験、`sake-lint` の順に考える。規則を足すなら自己試験を付ける。上限の数は上げない。
10. **整形の道具 (`cargo fmt`) をかけない。** 差分は自分の直した行だけにする。

PR を出す前に通すもの:

```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run -q --locked --profile test -p sake-lint
cargo run -q -p sake-ci -- lines origin/main   # コミットしてから
cargo test --locked -p <触れた crate>           # 触れた API のゲストは -p sake --test guests -- <名前>
```

マージの直前に最新の main を合わせ、上の初めの二つをもう一度通す。

PR の CI は 5 分で終わる分だけを走らせる (`crates/sake-ci/src/reach.rs`)。体験版、Windows の実ホスト、Node で Wasm を動かす試験、標本に入らないゲストは、
マージ後に main の毎時の run が確かめる。変えた場所が次に当たるときは、マージ前に手元で流す。

| 変えた所 | 流すコマンド |
|---|---|
| wasm に入る crate、`node/`、`sake-node`、多くのゲストが通る関数 | `cargo run -q -p sake-ci -- test origin/main` (手元は Node の試験も全て選ぶ。Node 24 以上) |
| `sake-host-native` (Windows で) | `cargo build --release -p sake-cli` の後、`cargo run -q --release -p sake-guestbuild --bin native-guest -- sake <ゲスト名>` |
| 体験版の基準・台本 (`docs/trial-*`) | `cargo run -q --release -p sake-trials -- bench <sha>` か `-- stages <sha>` |

main の赤は Issue `main-full` に入った PR の番号と一緒に出る。マージしたら自分の番号が無いかを見て、自分の赤なら直す。

## ツールチェーン (動作検証済み)

Visual Studio が無くても **gnullvm ターゲット + llvm-mingw** でビルドできる (hello world の実行まで確認済み):

1. rustup のツールチェーン `1.100.0-x86_64-pc-windows-gnullvm`
   (`rustup toolchain install 1.100.0-x86_64-pc-windows-gnullvm --force-non-host --profile minimal` で導入済み)
2. llvm-mingw (20261202-ucrt-x86_64) を `~/llvm-mingw/llvm-mingw-20261202-ucrt-x86_64` に展開済み。
   中の `bin/x86_64-w64-mingw32-clang` が rustc の既定リンカ名と一致する
3. 使い方: PATH に llvm-mingw の bin を入れて gnullvm ツールチェーンを指定する

```sh
export PATH="$HOME/llvm-mingw/llvm-mingw-20261202-ucrt-x86_64/bin:$HOME/.cargo/bin:$PATH"
cargo +1.100.0-x86_64-pc-windows-gnullvm check -p sake
```

注意:
- 既定 (MSVC ターゲット) は link.exe が無く失敗する (Git Bash の `/usr/bin/link` は coreutils の別物)
- gnullvm を Strawberry Perl の mingw gcc でリンクすると起動時に access violation で落ちる (CRT 不整合)。
  llvm-mingw の clang を使うこと
- `node/` を動かすのは Node 24 以上 (翻訳したブロックがつなぎの表を import する。Node 22 は数千ブロックで読み込みが 1 個 3 ms になり、速さの測定にならない)
- ゲスト (i686 PE) のビルドには sake-testkit が要る: `cargo run -q --locked -p sake-testkit --bin sake-guest -- target/guest`
  (SAKE_LLVM_BIN 環境変数で LLVM を指定。clang は `C:\Users\kota\llvm-xz\clang+llvm-20.1.8-x86_64-pc-windows-msvc\bin` にもある)
- sake-ssa の smt の試験は外部の z3 が要る (`z3 -in` を対話で使う)。`~/z3/bin/z3.exe` (5.5.0) に置いてあり、
  PATH に `$HOME/z3/bin` を足せば全て通る。無ければ z3 を使う 22 件だけが "program not found" で失敗する
- `cargo flux` は `RUSTFLAGS='-L C:\Users\kota\.flux\sysroot\lib'` が要る。crate の中で
  `cargo flux check --only-check='def:モジュール::関数名'` なら一つだけ確かめられる (数秒)。
- sake-wasm より先 (wasmi・wasm-encoder・crate 自体の build script がある) は build script の
  リンクが要る。link.exe は無いので rust-lld を直接使う: RUSTFLAGS に
  `-L C:\Users\kota\.flux\msvcrt-overlay -C linker=<rust-lld.exe の場所> -C linker-flavor=lld-link` を足す
  (rust-lld は `~/.rustup/toolchains/nightly-2026-11-23-x86_64-pc-windows-msvc/lib/rustlib/x86_64-pc-windows-msvc/bin/`)。
  overlay には gnullvm の self-contained から写した system DLL の import lib (kernel32.lib など) と
  libucrtbase.a→libucrt.lib・libvcruntime140.a→libvcruntime.lib・msvcrt.lib の複写→libcmt.lib がある
- sake-cpu の `f80::math::tests::math_matches_the_host_libm_within_an_ulp` はホストの libm と比べるので
  環境に敏感: gnullvm では種によっては 2 ulp を超えて落ちる (HEAD でも同じ種で落ちることを確認済み。
  proptest-regressions に種を足さないこと。正規は MSVC の CI)。落ちたら
  `-- --skip math_matches_the_host_libm_within_an_ulp` で残りを走らせる。

## 検証の流儀

- `native-guest` (crates/sake-guestbuild) と試験が三者一致 (Windows 実機・sake 実ホスト・sake 偽ホスト) を確かめる本体
- golden は `guest/<名前>.golden`、実機での終了コードは 42 (例外は guest/guests.toml の exit)
- 設計規則は `cargo run -q --locked --profile test -p sake-lint` (最適化した試験のビルドを使う)
- ゲストの登録: `guest/guests.toml` に `[[guest]]` を一つ (定数・`sake-guest`・実機の照合の一覧と、golden と比べる試験
  `crates/sake/tests/guests.rs` はそこから作られる)
