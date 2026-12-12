# sake

32 ビットの Windows の実行ファイルを、[kome](https://github.com/komodaru/kome) の上で動かすランタイム。

- 構成と責務: [docs/architecture.md](docs/architecture.md)
- 実装している API と契約: [docs/apis.toml](docs/apis.toml)
- masu の既存コードの扱い: [docs/masu-inventory.md](docs/masu-inventory.md)
- [拡張前レビューと kikizake の実行方法](docs/review-2026-12-12.md)
- [倉庫番の全 3 面を Windows の結果と比較する](docs/sokoban.md)
- プロファイラー: [docs/profiler.md](docs/profiler.md)

```sh
cargo run -q -p sake-lint      # 規則
cargo test --workspace         # 試験 (clang・lld-link・llvm-dlltool が要る)
cargo run --release -p sake -- run <実行ファイル> [--root <C:\ にするディレクトリ>]
cargo run --release -p sake-prof -- run <実行ファイル> -o game.sakeprof   # 計測して実行 (docs/profiler.md)
```

## ライセンス

[PolyForm Noncommercial License 1.0.0](LICENSE)。非営利の目的に限って使える。営利の目的で使うには、著作権者の別の許諾が要る。
