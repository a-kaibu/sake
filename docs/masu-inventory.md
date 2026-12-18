# a-kaibu/masu の既存コードの棚卸し

masu (旧 vnbox) の `crates/koji`・`crates/kura`・`crates/sake` を、新しい sake から見て四つに
分ける。masu そのものは作り変えない。調べた revision は `66f614a`。

- **移植**: 設計を保ったまま、新しい構成の型と契約に合わせて持ってくる。
- **仕様参照**: コードは持ってこず、Windows の振る舞いの知見 (どの値を返すか) を読む。
  新しい sake では、その振る舞いを Windows 実機の出力で確かめ直してから実装する。
- **検証資料のみ**: 試験の題材、実機の出力、比較の道具として使う。
- **置き換え**: 新しい設計の部分 (kome、sake-cpu、実行統括) が役割を引き継ぐ。

| masu の部分 | 規模 | 分類 | 新しい sake での扱い |
| --- | --- | --- | --- |
| `koji/src/interp` (x86 の解釈実行、x87・SSE・AVX) | koji 全体で約 3.3 万行 | 置き換え (整数命令) / 仕様参照 (x87・SSE) | 整数命令は sake-cpu が実機との差分試験つきで持つ。x87・SSE は sake-cpu へ足すときに、masu の丸め・例外の知見を読み、実機の差分試験で確かめる |
| `koji/src/jit` (Wasm への翻訳) | 同上 | 仕様参照 | 設計の段階 5 以降 (基準の Wasm 実行器)。参照実行器との比較を前提に作り直す |
| `koji/src/f80.rs`・`round.rs`・`fpu.rs` | 同上 | 移植候補 | 80 ビット浮動小数点の算術は OS に依らない。sake-cpu の x87 を作るとき、型と試験 (TestFloat) を付けて移す |
| `kura` (ブラウザの実行基盤、表示、音、VFS、スナップショット) | 約 8.6 万行 | 置き換え / 仕様参照 | ホストの実装 (`host::Storage`・`Clock`・`Console` の Web 版) として作り直す。VFS の重ね合わせ・保存の扱いは仕様参照 |
| `sake/src/pe.rs`・`imageload.rs`・`dllpath.rs` | sake 全体で約 25 万行 | 置き換え / 仕様参照 | 解析と配置は新しい `pe.rs`・`load.rs`。DLL の探索順は、DLL の読み込みを足すときに仕様参照 |
| `sake/src/k32.rs`・`kern`・`nt*.rs`・`files.rs`・`curdir.rs`・`fullpath.rs`・`shortname.rs` | 同上 | 仕様参照 | パスの解釈、エラーコード、共有の条件の知見を読む。新しい `win/kernel32/path.rs`・`svc/files.rs` は台帳 (`docs/apis.toml`) の範囲を実機で確かめながら広げる |
| `sake/src/mem.rs`・`vm*`・`pool.rs`・`mem_proofs.rs` | 同上 | 置き換え | メモリの対応づけは kome、確保 API の意味は `win/kernel32/vm.rs` |
| `sake/src/process.rs`・`tls.rs`・`fiber.rs`・`apc.rs`・`ntsync.rs`・`timerq.rs`・`iocp.rs` | 同上 | 仕様参照 | スレッド・待機・同期の資源の寿命は kome。Windows 側の意味 (APC の配送、TLS の索引) を足すときに読む |
| `sake/src/seh.rs`・`seh64.rs` | 同上 | 仕様参照 | x86 の例外ハンドラの配送は `win/kernel32/seh/` にある (Windows 実機の golden で確かめた)。x64 の表による巻き戻しを足すときに読む |
| `sake/src/gdi*`・`user`・`d3d*`・`ddraw`・`gl*`・`dwrite`・`wic*`・`d2d` | 同上 | 仕様参照 | グラフィックスは kikizake・shirusu の Windows の測定 (goldens) と合わせて、Personality とサービスの境界を決めてから作る |
| `sake/src/dshow*`・`mf*`・`wmvcore`・`acm`・`xaudio2`・`dsound` 系 | 同上 | 仕様参照 | 動画と音は、ホストの出力の契約を決めてから |
| `sake/src/crt*`・`msvcp*`・`cxx*`・`guest_crt*.bin` | 同上 | 検証資料のみ | CRT は Windows の DLL をゲストとして動かす方向で扱う。同梱のバイナリは比較の題材 |
| `sake/src/*_tests.rs`・`*_golden.txt`・`specs*.txt` | 同上 | 検証資料のみ | 期待値の出どころを確かめてから、新しい sake の縦断シナリオやゲストに移す。Windows 実機で確かめていないものは移さない |
| `tests/winref` (Windows 実機の比較の道具と goldens) | — | 検証資料のみ | 新しい sake の Windows の比較 (CI `windows`) に、goldens の形式と既知の差の扱いを合わせる |
| `crates/kome` (masu の中の旧 kome) | — | 置き換え | komodaru/kome を revision で固定して使う |

## 次に移すものの順

設計の段階 4 から 5 の範囲では、次の順に広げる。どれも、台帳に契約を書き、ゲストを足し、
Windows 実機の出力を golden にしてから実装する。

1. DLL の読み込み (Windows の DLL をゲストとして読む) と、その前提の TLS・例外ハンドラ。
2. x87 と SSE の命令 (`koji/src/f80.rs` を移し、実機の差分試験を足す)。
3. ファイルの API の残り (`SetFilePointer`、`GetFileSize`、`FindFirstFile` 系)。
4. ホストの Web 版 (`kura` の役割)。
