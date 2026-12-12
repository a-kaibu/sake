# 倉庫番の完走試験

[openm1ke/C-games の sokoban.c](https://github.com/openm1ke/C-games/blob/7fe17fffca519adec0981d841f4df5410505ea45/sokoban.c) を Windows x86 用にビルドする。盤面、移動、クリアの判定は原本のまま。端末の行編集とエコーの設定を省き、標準入力はファイルから読む。グラフィックス、音声、リアルタイムの入力は対象外。

Rust とゲストのビルドに使う LLVM ツールが必要。初回は上記ソースを取得し、以降は同じ SHA-256 のローカルファイルを使える。

```sh
cargo build --release --locked -p sake-prof
python -B scripts/ci/sokoban.py
target/release/sake-prof report target/games/sokoban/optimizing.sakeprof -o target/games/sokoban/clear.html
```

1 面は 23 手、2 面は 27 手、3 面は 247 手。各面の末尾に次へ進む空白だけを送る。参照実行の標準出力を Windows の msvcrt.dll で同じ実行ファイルを動かしたときの記録と照合する。全 60,300 バイトには 297 手の途中経過、3 回のクリア表示、最後の祝辞、端末の制御文字が含まれる。baseline と optimizing は参照実行の記録を `--cross` で再生し、全実行で終了コード 0 と例外なしを要求する。

## 2026-12-12 の計測

不足していた `printf` と `getchar` を実装して初めて完走した時点と、同じゲストの書式処理を改善した後を比べた。書式指定が単純な `%c` の処理を短縮し、32 ビットに収まる整数で 64 ビット除算を省いた。

| 全面クリアまで | 改善前 | 改善後 |
| --- | ---: | ---: |
| ゲスト命令数 | 12,273,817 | 7,931,615 |
| optimizing の JIT 呼び出し数 | 2,081,684 | 1,137,801 |

Windows 上の LLVM 20.1.8 で計測。命令数はビルドに使うコンパイラでも変わる。実時間の改善率や他のゲームへの効果はこの数字から推定しない。`target/games/sokoban/` に生の出力 `game.out`、制御文字を除いた全盤面 `boards.txt`、再生記録 `game.trace` が残る。
