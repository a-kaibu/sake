# 倉庫番の完走試験

[openm1ke/C-games の sokoban.c](https://github.com/openm1ke/C-games/blob/7fe17fffca519adec0981d841f4df5410505ea45/sokoban.c) を Windows x86 用にビルドする。盤面、移動、クリアの判定は原本のまま。端末の行編集とエコーの設定を省き、標準入力はファイルから読む。コンソール版と、試験用のウィンドウを付けた版を順に実行する。

Rust とゲストのビルドに使う LLVM ツールが必要。初回は上記ソースを取得し、以降は同じ SHA-256 のローカルファイルを使える。

```sh
cargo build --release --locked -p sake-prof
python -B scripts/ci/sokoban.py
target/release/sake-prof report target/games/sokoban/optimizing.sakeprof -o target/games/sokoban/clear.html
```

1 面は 23 手、2 面は 27 手、3 面は 247 手。各面の末尾に次へ進む空白だけを送る。両版の参照実行の標準出力を Windows の msvcrt.dll でコンソール版を動かしたときの記録と照合する。全 60,300 バイトには 297 手の途中経過、3 回のクリア表示、最後の祝辞、端末の制御文字が含まれる。baseline と optimizing は参照実行の記録を `--cross` で再生し、全実行で終了コード 0 と例外なしを要求する。

## ウィンドウ版の検査

原作には画面や音の Win32 処理がない。[試験用のアダプター](../scripts/ci/sokoban_window.c) が入力待ちのたびに以下の処理を行う。

- 盤面を 32 ビットの DIB に写し、`StretchDIBits` で 96×80 に拡大する。`ReleaseDC` でホストに届いた全 300 画面を Windows の文字出力から独立に計算した画素の SHA-256 と照合する。
- 一手ずつ自分の窓に `WM_KEYDOWN` と `WM_KEYUP` を投函し、`GetMessageA` と `TranslateMessage` を経た `WM_CHAR` の文字でゲームを進める。キーボード機器やフォーカス移動は対象外。
- 各面の確認時に waveOut で 8 kHz、モノラル、16 ビットの確認音を 50 ms 鳴らす。分割のされ方にかかわらず 800 バイト全てを順番に検査する。検査対象はホストに届く PCM まで。

記録は `target/games/sokoban/window/` にある。DirectDraw・DirectSound を使うゲームの互換性はこの試験から判断できない。

## 2026-12-12 の計測

不足していた `printf` と `getchar` を実装して初めて完走した時点と、同じゲストの書式処理を改善した後を比べた。書式指定が単純な `%c` の処理を短縮し、32 ビットに収まる整数で 64 ビット除算を省いた。

| 全面クリアまで | 改善前 | 改善後 |
| --- | ---: | ---: |
| ゲスト命令数 | 12,273,817 | 7,931,615 |
| optimizing の JIT 呼び出し数 | 2,081,684 | 1,137,801 |

Windows 上の LLVM 20.1.8 で計測。命令数はビルドに使うコンパイラでも変わる。実時間の改善率や他のゲームへの効果はこの数字から推定しない。`target/games/sokoban/` に生の出力 `game.out`、制御文字を除いた全盤面 `boards.txt`、再生記録 `game.trace` が残る。

### ウィンドウ版を使った追加計測

`a6bee2a` のウィンドウ版ではゲストの命令の 81.8% が msvcrt.dll にあり、API ごとの所要時間は StretchDIBits が最も長かった。すでに緩衝を持つ流れへの出力でファイル記述子の表を引かず、SRCCOPY では三項の論理演算を展開せずに転送元を返すようにした。ロック、緩衝の貸し借り、画素の選択は共通の処理を使う。

| 全面クリアまで | a6bee2a | 追加の変更後 |
| --- | ---: | ---: |
| コンソール版の命令数 | 7,931,615 | 7,788,626 |
| ウィンドウ版の命令数 | 8,721,752 | 8,578,763 |
| ウィンドウ版の optimizing の JIT 呼び出し数 | 1,152,461 | 1,141,987 |
| StretchDIBits 300 回の合計時間の中央値 | 110.04 ms | 100.44 ms |

同じゲストを使い、各ビルドで採った記録を optimizing で 5 回ずつ、毎組の先後を入れ替えて再生した。時間はこの Windows ホストでの参考値。CI では `python -B scripts/ci/test_sokoban.py` で、画面の抜け、音の破損、クリア順の違い、各実行器の異常終了を見逃さないことも確かめる。
