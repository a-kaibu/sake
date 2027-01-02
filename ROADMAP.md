# sake の進み具合とこれから

今の数 (API の実装状況、負債、Linux、Mac、体験版) は、毎朝ソースから数え直して
[progress ブランチの progress.md](https://github.com/a-kaibu/sake/blob/progress/progress.md) に置く。このファイルに数は書かない。

手元で数えるには:

```sh
cargo run -q -p sake-progress -- report . target/progress "$(date -u +%Y-%m-%dT%H:%M)" "$(git rev-parse --short=8 HEAD)"
```

## 数え方

- 主な数は、実際のアプリが使う関数のうち sake にあるもの。一覧は `docs/app-imports` で、動かすために直してきた体験版と普通のアプリ
  (`fixed`、体験版は短い番号だけ) と、足した時に手を入れていなかったアプリ (`unseen`、公式の配布元から取りハッシュか署名を確かめた
  32 ビット版) に分けて出す。多くのアプリが使う関数ほど重い。まだ無いものは使うアプリの多い順に並ぶ。アプリを足すときは、展開した置き場を
  `sake-progress imports . 置き場 docs/app-imports/unseen/名前.tsv` に読ませる (読むだけで動かさない)。GetProcAddress で引く名前は、
  ファイルに書かれた大文字を含む名前から拾うので、呼ばない名前も混じることがある。
- 次の数は、公開の説明がある関数 (`docs/documented-exports.tsv`、windows-sys の宣言)。CRT の DLL は含まない。
- 参考: 実機の DLL が公開する名前の全て (`guest/exports*.golden`)。内部用の名前も入る。
- 「sake にある」は、関数の表かゲストの中の DLL が持つこと。
- COM の方法: sake の表にあるインターフェイスの方法のうち、中身があるもの。表に無いインターフェイスは分母に入らない。
- Linux: 実装しているシステムコールの番号の数。
- Mac: libSystem・libobjc・Foundation・AppKit の名前の数 (本物の一覧を持たないので割合は出さない)。
- 負債: `architecture.toml` の上限の合計、300 行を超える `.rs`・`.mjs`、`cases!` の種類と `unsupported(` の呼び出し。
- 純粋な側: 製品の crate のうち sake に依存せず、ホストに触らないファイルの行 (空行・コメント・試験・証明を除く)。

## これからの順番

1. 負債を返し切る: 状態に触る側の計算を純粋な crate へ移し、失敗を隠しうる所を無くし、1 ファイルを 300 行ぐらいに分ける。
2. 構造を作り直す: 状態を一つにまとめた Machine と、次の一歩を決める step にする。
3. 断る使い方を、アプリがよく通る順に測って埋める。
4. Windows の穴を埋める: Direct3D 12 の描画、Direct2D・DirectWrite・GDI+・DXGI の残り、まだ無い Media Foundation。
5. x64 のプログラムから呼べる関数を増やす。
6. Linux と Mac: コマンドに続けて、GUI のアプリを動かす。
