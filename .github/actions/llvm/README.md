# ゲスト用の LLVM 23.1.7

リポジトリのルートで下の手順を実行すると、CI と同じ [llvm-mingw 20261202](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261202) を `target/toolchains` に置く。
一度目は配布物の SHA-256 を照合してから展開する。二度目からは記録した SHA-256 と道具の版を確かめて再利用する。
別のシェルを開いたときも、同じコマンドでそのシェルの環境変数を設定できる。

## Linux x64・arm64 と macOS Intel・Apple シリコン

Rust、`curl`、xz を開ける `tar`、Linux の `sha256sum` か macOS の `shasum` が要る。

```sh
mkdir -p target &&
rustc --edition=2024 .github/actions/llvm/install.rs -o target/sake-llvm &&
SAKE_LLVM_BIN="$(target/sake-llvm target/toolchains)" &&
export SAKE_LLVM_BIN PATH="$SAKE_LLVM_BIN:$PATH"
```

## Windows x64 (PowerShell)

ホスト用の実行ファイルを作れる Rust と、Windows 同梱の `curl.exe`、`certutil.exe`、`tar.exe` が要る。

```powershell
New-Item -ItemType Directory -Path target -Force | Out-Null
rustc --edition=2024 .github/actions/llvm/install.rs -o target/sake-llvm.exe
if ($LASTEXITCODE -ne 0) { throw 'インストーラを作れなかった' }
$bin = & .\target\sake-llvm.exe target/toolchains
if ($LASTEXITCODE -ne 0) { throw 'LLVM を用意できなかった' }
$env:SAKE_LLVM_BIN = $bin
$env:Path = "$bin;$env:Path"
```

## 確認

設定したシェルで `clang --version` と `ld64.lld --version` が 23.1.7 を返すことを確かめる。
ゲストを作るには `cargo run -q --locked -p sake-testkit --bin sake-guest -- target/guest` を使う。

GitHub Actions では `- uses: ./.github/actions/llvm` をビルドの前に置く。
`--github` を付けて起動し、後続のステップ用に `GITHUB_ENV` に `SAKE_LLVM_BIN` を、`GITHUB_PATH` に同じディレクトリを追記する。
