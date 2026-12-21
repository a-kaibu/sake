# sake のビルド環境メモ (このマシン: Visual Studio なし)

ビルドと検証のやり方だけを書く。Windows 実機で測った API の規則は docs/measured/<DLL>.md に置く (lint agents-env)。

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

篩型 (Flux) のローカル検証も、Visual Studio が無いまま動く (2026-12 確立)。`cargo flux` は MSVC ツールチェーンで動くが、lld の偽 link.exe と CRT の偽 .lib でビルドが通る:

1. `~/fluxlink/link.exe` — rust-lld.exe の写し (lld は argv[0] の名前で Windows の linker として振る舞う)。
   元は `~/.rustup/toolchains/nightly-2026-11-23-x86_64-pc-windows-msvc/lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe`
2. `~/.flux/msvcrt-overlay/` — kernel32.lib などの偽 .lib (LLVM の import ライブラリ)
3. 実行:

```sh
export PATH="$HOME/fluxlink:$HOME/.cargo/bin:$PATH"
export LIB="C:\Users\kota\.flux\msvcrt-overlay"
RUSTFLAGS="-L C:\Users\kota\.flux\sysroot\lib" cargo flux -p sake
```

`RUSTFLAGS` の `-L` は flux_core の解決に必須 (scripts/ci/flux.sh と同じ)。linker の旗を混ぜてはいけない — link.exe の偽物が PATH にあれば要らない。flux のツールチェーンは nightly-2026-11-23-x86_64-pc-windows-msvc (rust-toolchain.toml ではなく flux の sysrootが決める)。検証は CI と同じく crate ごと。

## 検証の流儀

- `scripts/ci/windows.sh` が三者一致 (Windows 実機・sake 実ホスト・sake 偽ホスト) を確かめる本体
- golden は `guest/<名前>.golden`、実機での終了コードは 42 (例外は guest/guests.toml の exit)
- 設計規則は `cargo run -q --locked -p sake-lint`、API 台帳は docs/apis.toml、CRT 台帳は docs/crt.toml
- ゲストの登録: `guest/guests.toml` に `[[guest]]` を一つ (定数・`sake-guest`・windows.sh の一覧と、golden と比べる試験
  `crates/sake/tests/guests.rs` はそこから作られる)。docs/tests.txt に `sake::guests <名前>::...` の 2 行を足す
