# sake

32 ビットの Windows の実行ファイルを、[kome](https://github.com/komodaru/kome) の上で動かすランタイム。

- 構成と責務: [docs/architecture.md](docs/architecture.md)
- 実装している API と契約: [docs/apis.toml](docs/apis.toml)
- masu の既存コードの扱い: [docs/masu-inventory.md](docs/masu-inventory.md)
- [拡張前レビューと kikizake の実行方法](docs/review-2026-12-12.md)
- [倉庫番の全 3 面を Windows の結果と比較する](docs/sokoban.md)
- プロファイラー: [docs/profiler.md](docs/profiler.md)

```sh
cargo run -q --profile test -p sake-lint  # 規則
cargo test --workspace         # 試験 (clang・lld-link・llvm-dlltool が要る)
cargo run --release -p sake-cli -- run <実行ファイル> [--root <C:\ にするディレクトリ>]
cargo run --release -p sake-cli -- mac <Mac の実行ファイル> [引数…]   # 静的リンクの x86-64 のコマンド (ファイルはメモリの中だけ)
cargo run --release -p sake-cli -- prof run <実行ファイル> -o game.sakeprof   # 計測して実行 (docs/profiler.md)
```

## コンパイラだけを試す

[`sake_wasm::compiler::Compiler`](crates/sake-wasm/src/compiler.rs) は 32 ビット x86 の命令バイトから、
最適化した基本ブロックを一つ作る。Windows、実行ファイル、実行器、ゲストのメモリは要らない。
返すのは sake の ABI に従う Wasm module で、単独で起動するプログラムではない。

```rust
use sake_wasm::compiler::{Compiler, Passes};

let bytes = [0x8B, 0x45, 4, 0x8B, 0x4D, 4, 0xEB, 0]; // 同じ番地から二度読む
let normal = Compiler::default().compile(0x1000, &bytes, None).unwrap();
let compare = Compiler::new(Passes { dedupe_loads: false, ..Passes::default() });
let separate = compare.compile(0x1000, &bytes, None).unwrap();
assert_eq!((normal.effects, separate.effects), (1, 2));
```

簡約 (`simplify`) と重複ロードの除去 (`dedupe_loads`) は既定で両方行う。切り替えるのは翻訳時だけ。
`block.bytes` は入力のうち訳した長さ、`block.wasm.len()` は出力のバイト数。`stop` が区切りの理由。
先頭から訳せないときは `Error::Empty`、生成できなければ `Error::Unemitted` を返す。
続きの翻訳、baseline への切り替えや実行は呼び出し側の仕事。

```sh
cargo test --locked -p sake-wasm --test compiler               # バイト列・計数・Wasm 検証
cargo test --locked -p sake-wasm --test differential compiler:: # 生成物を Wasmi で参照実行と照合
cargo tree --locked -p sake-wasm -e normal                      # 通常の依存に実行器は含まない
```

## ライセンス

[PolyForm Noncommercial License 1.0.0](LICENSE)。非営利の目的に限って使える。営利の目的で使うには、著作権者の別の許諾が要る。
