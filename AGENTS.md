# sake のビルド環境メモ (このマシン: Visual Studio なし)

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

## 検証の流儀

- `scripts/ci/windows.sh` が三者一致 (Windows 実機・sake 実ホスト・sake 偽ホスト) を確かめる本体
- golden は `guest/<名前>.golden`、実機での終了コードは 42 (例外は windows.sh の exits)
- 設計規則は `cargo run -q --locked -p sake-lint`、API 台帳は docs/apis.toml、CRT 台帳は docs/crt.toml
- ゲストの登録: `crates/sake-testkit/src/lib.rs` に const 3 つ (実行ファイル・golden・終了コード)、
  `crates/sake/tests/<名前>.rs` にシナリオテスト、`scripts/ci/windows.sh` の guests 配列

## 測定済みの GDI 規則 (2026-02 セッション群で確定・コミットに分散)

- TransparentBlt/StretchBlt 拡大: 中央サンプル floor((2x+1)·sw/(2·dw))。StretchBlt 縮小: BLACKONWHITE=AND・WHITEONBLACK=OR・COLORONCOLOR=中央1画素・HALFTONE=端点写像 x·(sw−1)/(dw−1)
- PlgBlt: 逆アフィンを整数の有理数演算で (床への除算 floor_div、clippy の浮動小数点禁止を回避)
- GradientFill: 16bit 道は切り捨て補間、8bit は上位バイト。番号検査は off-by-one で寛容 (>nvertices でのみ FALSE)
- LineTo: 終点を含まない・位置は終点へ・浅い線は主軸に進め従軸は真ん中丸め (2i·minor+major)/(2·major)
- Rectangle: [l,r)×[t,b) ブラシで塗り枠をペンで上書き
- 実機測定の手順: このマシン自体が Windows 実機。sake-testkit でビルド後に  を直接実行するだけ (終了コード 42 が正常)。ssh は要らない
- プローブ定式: 位置符号 0x40+x・bottom-up DIB の device 行 0 は memory 行 height−1・登録4箇所+def+空golden・実機測定が唯一の権威 (kikizake golden は別マシンでズレることがある)

## テキスト計測 (gditext.golden で確定)

- 既定フォント (SYSTEM_FONT) の計測: 高さ 18・上がり 16・下がり 2・内行間 0・外行間 2・平均幅 8・最大幅 16・太さ 400。TEXTMETRICA は実機では 53 バイトだけ書く (56 バイト構造体の末尾 padding は残る)。残りの LONG は overhang 0・digitized aspect 96/96、BYTE は first 0x20・last 0xff・default 0x80・break 0x20・italic/underline/strike 0・pitch 1・charset 0x80
- GetTextExtentPoint32A: 幅は ASCII 95 文字の実測表 (crates/sake/src/win/gdi/text.rs WIDTHS) の和、高さは空でなければ 18。ASCII 外と既定外フォントは unsupported — 日本語ゲームの文字列はここで止まるので、cp932 の幅の測定が次の課題
- GetTextExtentExPointA: fit/lpDx は ANSI 版ではバイト単位。cp932 の 2 バイト文字は両バイトに同じ累積幅。fit NULL なら maxwidth を無視する。lead byte に続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ済み)
- 実機では NULL の文字列を渡すとクラッシュする (プローブから外した)
- SetTextAlign は値を確かめず覚えて前の値を返す。GetCurrentObject は選べない種類 (領域 8 など) に 0 を返す (unsupported ではない)
- SetPaletteEntries はパレットの終わりまでに収まった数を返す

## 次の手 (lines.txt 残り)

Ellipse 654 ケースが最大。他に Polygon/RoundRect/Arc/Chord/ROP2。pen は style 0・width 1 のみ対応済み。
Arc/Chord/Pie は guest/gdiarc.golden に実機測定済み — 中点楕円の走査とは違う独自の弧走査で未解明。

## RoundRect の測定済みデータ (未実装 — guest/gdiround.golden)

角の弧は中点楕円の 4 分弧で完全一致するが、まっすぐな辺の繋ぎ方に非対称がある:
- 箱 (1,1)-(13,11) 角 6x4: 上辺 x3-10・下辺 x2-11 (下辺の方が両側に 1 画素ずつ長い)
- 角 4x2 と 8x6 では上辺=下辺で対称 — 非対称は角の縦横比に依存するらしく規則は未解明
- 角の弧そのものは両対象とも中点楕円 (ellipse と同じ) の象限切り出しで一致済み
- null.dc=FALSE、角 0x0 は TRUE (直矩形になる)
保留理由: 実ゲームでの使用が稀で費用対効果が悪い。再開するときは下辺の繋ぎ規則の仮説検証から。

## 楕円領域 (CreateEllipticRgn) — 未解明で保留

実機測定 256 サイズのオラクルは kikizake (`cases/region.txt` ellipse-1..16 + `golden/region-32/stdout.txt`) にある。
解析済みの事実: 行数は h-1 (奇数幅ではさらに上下 1 行ずつ欠けることがある)、中央行は x0..w-2 の全幅、
Wine の Zingl アルゴリズム (win32u/region.c の CreateRoundRectRgn) は退化サイズでしか一致しない (71/256)。
Windows は両端・下端を 1 縮めた内側で、行ごとの幅が Wine より狭い独自の走査をしている。
guest/gdiellrgn.c (プローブ) と target/gdiellrgn-real.txt (実機測定) が作業ツリーに保全してある。

## メモリフォント/TextOut アークの引き継ぎ (2026-02)

- `target/textfont-scan-backup.rs`: 走査変換 (samples/slanted/pixels_mono/clip_rows/rects/extent_width) の kikizake 移植版。dead code だったためコミットから外した — TextOut アークで textfont.rs に戻す
- `target/gdifont-full-measure.txt`: 高さ 0 (a0 ケース) と GetGlyphOutlineA を含む完全な実機測定。高さ 0 の既定サイズ規則 (実測 h=29/asc=20/desc=9、モデルは 26/18/8) と GLYPHMETRICS+ビットマップ出力は未実装
- 罠: apis.toml の挿入は最初の `[[api]]` の前に書くと散文ヘッダを壊す — エントリは名前順で最初の実エントリの前に。sake-guest.rs にも exe の登録が必要 (lib.rs の const とは別)
- 罠: LOGFONT の負の高さは u32 のビット列 — `i32::from_le_bytes(v.to_le_bytes())` でビットキャスト (try_from は失敗する)
- memfont の文字は ASCII (0x20-0x7E) のみ対応・cp932 や extentex のメモリフォント経路は未測定で unsupported

## GetGlyphOutlineA の調査メモ (da027ff の後)

- 走査変換は textfont.rs に検証済みで入った (TextOutA/ExtTextOutA が三者一致)。glyph のビットマップ化は kikizake gdifont.rs の glyph に規則がある: 黒い箱は上がりと下がりの範囲の行、ビットマップは上から下で行は DWORD 揃え、原点は (x0, r1+1)
- **実装のパッチは target/handoff/glyphoutline-impl.patch に保全** (text.rs の API 本体 + textfont.rs の glyph_outline。コンパイルは通るが未検証)
- **プローブの試行は target/handoff/gdifont-probe-glyph.c に保全** — ただし実機で GDI_ERROR (0xffffffff) が返る未解明の問題あり。target/gdifont-full-measure.txt の昔の測定では成功していた (a16: need=0x24, bx=8, by=9, ox=2, oy=7, inc=9, bits=f8×5+00×2+3f×2) ので、MAT2 の渡し方かフォントの状態に違いがあるはず。measure 内でフォントを選んだまま呼んでも失敗した
- **罠1**: sake-testkit のビルドのハッシュのディレクトリはソースが変わると変わる。決め打ちのパスで exe を写すと古いバイナリで測定してしまう。mtime で最新を選ぶこと
- **罠2**: ヒアドキュメント (<<'EOF') 経由の Python でも C ソースの 
 が生の CR に壊れることがある。エスケープを含む C を生成するときは write ツールでスクリプトを書いてから実行すること。壊れたときは生の CR が文字列リテラルに混入するのでバイトレベルで修復する
- 検証するときは: パッチを適用 → プローブを正しく動く形に直す → 実機測定が target/gdifont-full-measure.txt の値と合うことを確認 → golden に採用 → 三者一致


## 斜体のドロップアウト — 逆解析の中間成果 (次スレッドの土台)

合成斜体の走査変換で、kikizake モデルが「測っていない」として None を返す2つの場合について、
実機測定 (guest/gdidraw.c の斜体ブロックは未コミットの実験版で測定) と幾何解析で機構を特定した。
全資産は `target/handoff/` に保全: 解析台 (`slantlab.py` TTF パーサ+走査再現、`slantanal.py`
span 帰属解析、`slantvert.py` 垂直被覆解析)、span データ (`italic-spans.txt`)、試行実装
(`dropout-attempt.patch`、`textfont-dropout-attempt.rs`)、試行結果 (`italic-attempt-result.txt`)。

### 確かめたこと

- **純粋な走査線包含だけで実機と 5 画素以外一致** (太字 700 + 斜体の "ABab"、高さ 16)。
  ずれは全て実機側にだけある画素 (ドロップアウトで灯す分)。
- **水平ドロップアウト** (走査線行で画素の真ん中が横切りに入らない、i0 > i1):
  実例 B グリフ rect0 行 j=6 で横切り [5.575, 6.482] px。実機は画素 6 を灯す
  (太字で 7 にも広がり画面では 2 画素)。横切りの中央 6.03 を含む画素・重なりの大きい画素・
  右端を含む画素のどれでも 6 になり、規則はこの1例では絞れない。
- **垂直ドロップアウト** (列が平行四辺形に覆われるのに走査線で灯らない):
  実例 A rect0 列 8 で覆い y ∈ [-0.48, 0.28] px、走査線で灯る行なし。実機は行 j=-1 に灯す
  (太字の広がりと合わせて幅 6 の行になる)。覆いの中点 -0.1px に近い行は j=-1 (-0.5、距離 0.4)
  vs j=0 (0.5、距離 0.6) で j=-1 と一致。
- **太字の合成はドロップアウト画素にも及ぶ** (灯した画素の右隣を足すのは描画の最後)。

### 未解明 (試行実装は不一致が残った)

- 垂直ドロップアウトの**行の選び方**: 中点最近行で実装すると b グリフで実機より 1 行高く灯いた
  (画面行 4 に灯し実機は行 5)。覆いの下端の行か、太字との相互作用の見落としがある可能性。
- **ペン位置の帰属に未解決の矛盾**: (37,5) は前進幅 8 仮定では b の grid 9 になるが、どの矩形の
  覆い範囲にも入らない。太字で前進が +1 されるか、帰属の前提が間違っている可能性。
- 水平ドロップアウトが空行に**複数**灯す条件 (試行では実機にない画素 20,27,28 が出た —
  中央画素を無条件に灯すのは過剰)。「もう片方が灯っていれば灯さない」のような抑制規則があるはず。

### 次スレッドの手順

1. `target/handoff/dropout-attempt.patch` を適用し、`slantanal.py`/`slantvert.py` で帰属を精査
   (太字の前進幅への影響をまず実機測定で確かめる: GetCharWidth32A を斜体+太字で測る)。
2. 水平ドロップアウトの抑制規則: kikizake の非斜体の規則 (もう片方が灯っていれば灯さない) を
   斜体に一般化する形で試す。
3. プローブの斜体ブロックは `target/gdidraw-template.c` に残っている。実験版実装で三者一致したら
   コミットできる。
