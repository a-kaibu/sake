# 倉庫番の完走試験

[openm1ke/C-games の sokoban.c](https://github.com/openm1ke/C-games/blob/7fe17fffca519adec0981d841f4df5410505ea45/sokoban.c) を Windows x86 用にビルドする。盤面、移動、クリアの判定は原本のまま。端末の行編集とエコーの設定を省き、標準入力はファイルから読む。コンソール版、GDI + waveOut 版、DirectDraw 7 + DirectSound 版の順に実行する。

Rust とゲストのビルドに使う LLVM ツールが必要。初回は上記ソースを取得し、以降は同じ SHA-256 のローカルファイルを使える。

```sh
cargo build --release --locked -p sake-prof
python -B scripts/ci/sokoban.py
target/release/sake-prof report target/games/sokoban/directx/optimizing.sakeprof -o target/games/sokoban/directx/clear.html
```

1 面は 23 手、2 面は 27 手、3 面は 247 手。各面の末尾に次へ進む空白だけを送る。3 版の参照実行の標準出力を Windows の msvcrt.dll でコンソール版を動かしたときの記録と照合する。全 60,300 バイトには 297 手の途中経過、3 回のクリア表示、最後の祝辞、端末の制御文字が含まれる。baseline と optimizing は参照実行の記録を `--cross` で再生し、全実行で終了コード 0 と例外なしを要求する。

## ウィンドウ版の検査

原作には画面や音の Win32 処理がない。[試験用のアダプター](../scripts/ci/sokoban_window.c) が入力待ちのたびに以下の処理を行う。

- 一手ずつ自分の窓に `WM_KEYDOWN` と `WM_KEYUP` を投函し、`GetMessageA` と `TranslateMessage` を経た `WM_CHAR` の文字でゲームを進める。キーボード機器やフォーカス移動は対象外。
- 12×10 の盤面を 96×80 に拡大する。同じ窓の原点に届いた全 300 画面を、Windows の文字出力から計算した画素の SHA-256 と照合する。画面と音の時刻の逆行も拒む。
- 各面の確認時に 8 kHz、モノラル、16 ビットの確認音を 50 ms 鳴らす。流れの開始・終了と、分割のされ方にかかわらず 800 バイト全てを順番に検査する。検査対象はホストに届く PCM まで。

[GDI 版](../scripts/ci/sokoban_gdi.c) は `StretchDIBits` と `ReleaseDC`、waveOut を使う。[DirectDraw 版](../scripts/ci/sokoban_ddraw.c) は通常の協調レベルでクリッパを窓に付け、主面へ `Blt` する。左上のマスが前回と同じならそこに透明色を置く。キーを無視すると 2 枚目で差が出る。

[DirectSound の確認音](../scripts/ci/sokoban_dsound.c) は二次バッファを使い、自然に停止するまで再生状態を確かめる。2 面目は複製した後で元に PCM を書き、複製先を再生する。5 ms 後に元から先頭 4 ms を無音に変える。書き込み前に消費済みの部分まで変われば照合に失敗する。

記録は `target/games/sokoban/window/` と `target/games/sokoban/directx/` にある。画面と音は試験用に付けたもの。市販ゲーム固有の DirectX の使い方、実機の描画タイミング、スピーカーから出る音は検証していない。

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

### DirectDraw の全画面転送

クリッパの窓のクライアント領域と転送先が一致する場合、ウィンドウの画素列へ直接拡大する。96×80×4 バイトの中間面を 300 回作って写し直す処理を省いた。累積 9,216,000 バイト分の中間面で、ピークメモリの差を表す数字ではない。

色キーと音の複製を試験に足す前の同じゲストで、変更前後を交互に 5 回ずつ optimizing で再生した。両方とも 8,746,840 命令、JIT 呼び出し 1,144,589 回。`IDirectDrawSurface7::Blt` 300 回の合計時間の中央値は 55.61 ms から 30.11 ms に減った。時間はこのホストでの参考値で、ゲーム全体の所要時間や部分更新には適用しない。
