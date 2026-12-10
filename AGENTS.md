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


## 斜体のドロップアウト — 解決済み (087924a)

合成斜体の走査変換は TrueType の simple dropout control の規則 3 で実機と一致する:

- 画素の真ん中が辺を含めて平行四辺形に入れば灯す (基本)
- 走査線が画素の真ん中を外す行: 両方の交差が同じ中心間の線分に入るなら**左の画素**を灯す
- 列の中心を結ぶ垂直線分に輪郭との両方の交点が入れば (両端が灯っていないとき) **下の画素**を灯す
- 太字の合成はドロップアウトの画素にも及ぶ。斜体は前進幅を変えず、太字は +1

"ABab" の太字斜体 (高さ 16) が画素単位で完全一致し、高さ 16/24 の単体文字の孤立測定とも
ほぼ一致 (target/gditalic-measure.txt)。既知の未解明は 1 件だけ: i24.B の垂直ドロップアウトで
実機は下ではなく上の画素を灯す (smart dropout control の中点規則に近い挙動) — 高さ 24 の
特定の幾何でのみ出る。反復用の Python 検証系は target/slantms.py と target/slantfull.py。

## Direct3D 7 の調査メモ (2026-02)

- **EnumDevices は実装済み** (`086c478`): IDirectDraw7→QueryInterface(IID_IDirect3D7)→EnumDevices
  で装置3つ (RGB Emulation・Direct3D HAL・Direct3D T&L HAL) を列挙。caps は測定値 236 バイト、
  呼び返しが 0 を返すと止まるが EnumDevices 自体は DD_OK。三者一致 (d3d7enum)
- **CreateDevice は測定着手・ブロッカーあり**: プローブは target/handoff/d3d7dev-probe.c。
  測定しようとすると create_surface が 0x887600d4 で失敗する — 32bpp・3DDEVICE なしの
  プレーンな面でも同じ失敗で、dddc.c (成功する) とパラメータは同じに見える。違いの候補:
  (1) dddc.c は DirectDrawCreateEx を直接 import、プローブは GetProcAddress 経由、
  (2) プローブは先に IDirect3D7 へ QueryInterface している。次は最小プローブで
  QI 前の create_surface が通るか確かめ、通るなら QI の副作用、通らないなら呼び出し経路の違いを詰める
- **レンダーステートの既定値オラクルは確保済み**: kikizake `golden/d3d7-32/stdout.txt` の
  `case rs-7` に全 256 ステートの既定値または hr 80070057 (E_INVALIDARG) — マシン非依存なので
  そのまま使える。装置作成は rgb/hal 共に 565・32 で ok (kikizake dev-7 系)。z24 は失敗 88760091
- IDirect3DDevice7 の vtable: SetRenderState はスロット 20・GetRenderState は 21 (0 起算、
  d3dtypes.h の宣言順)。プローブの宣言のしかたは target/handoff/d3d7dev-probe.c にある
- testkit 登録の罠: build.rs の GUESTS と sake-guest.rs の FILES は配列サイズを明示していて
  増やすときは両方を実数に合わせる (FILES は exe だけでなく dll/txt も数える)。
  windows.sh の guests に無い golden は lint の golden-on-windows に引っかかるので
  測定が済むまで登録してはいけない
- **vtable 配列は実機で検証済み**: IDirectDraw7→QueryInterface(IID_IDirect3D7)→EnumDevices の一連が
  このマシンで動き装置3つ (RGB Emulation・Direct3D HAL・Direct3D T&L HAL) を列挙できた。
  プローブは target/handoff/d3d7enum-probe.c、実機測定は target/handoff/d3d7enum-measure.txt
- **caps のマシン依存性**: RGB Emulation (ソフトウェア) の caps は kikizake の別マシンの golden と
  完全一致 (マシン非依存)。HAL/T&L HAL はマシン依存で値が違う — golden は測定マシンの値を再現する
  方針 (sake は測定マシンのふるまいを真似る仮想マシン)
- kikizake の資産: `runner/d3d7.c` は測定ランナーの完全な参照実装 (COM の手続き全部)、
  `golden/d3d7-32/stdout.txt` に列挙・装置作成・レンダーステート・Clear・三角形の golden。
  ソフトウェア装置のレンダーステートの既定値はマシン非依存なので kikizake の値がそのままオラクル
- 実装の足場: コールバックの反復は user/enumerate.rs の EnumWindows の型 (Reply::Call + Then)
  をなぞる。ただし EnumDevices の呼び返しは文字列と構造体へのポインタを渡すので
  ゲストメモリのスクラッチ領域の設計が先に要る (EnumWindows はスカラだけなので前例がない)
- プローブの罠: ddraw.dll は Release しないと終了でハングすることがある (測定は出切るので実害なし)。
  ヒアドキュメントで C を書くと \r\n が壊れる恒例の罠は write ツール回避が確実
- 楕円の塗りの追加制約 (2026-02 解析): 5x5 で行0 measured (1,3)・行1 (0,4)・行3 (1,3)。
  行1と行3は左の交差が同じ 0.5 なのに包含が違う — 画素中心を通るポリライン交差の単純な規則ではない。
  境界画素を [x0, x1) (左含む・右除く) で塗る仮説が有力 — ただし行ごとの境界抽出は
  「その行を離れるときの最後の x」でなければならないはず (max 抽出は誤り)。
  次: 歩行が行に滞在する間の x の系列を正確に追い、進入/退出のどちらが効くかを 5x5・6x6 の小サイズで手検証
- **楕円の塗り規則の突破口 (2026-02)**: 5x5 と 6x6 で完全一致した規則 — (1) 上半分の各行は
  Zingl 歩行の境界画素 (x0, x1) に対し **[x0, x1) で塗る (左の境界は含み右の境界は除く)**、
  (2) 下半分は上半分の鏡像 (行は上下対称)、(3) 行数は h-1 (最下行は無い)。
  検証: 5x5 walk (0,4,2,2),(0,4,3,1),(1,3,4,0),... → row0 [1,3) row1-2 [0,4) row3=row0 の鏡像 ✓。
  6x6 も全行一致。**未解明は複数状態が同じ行を描く場合の x の選び方だけ**: 8x6 row0 は
  状態 (2,5),(3,4),(4,3) が y1=0 を描くが measured [3,4) — 最初でも最後でも min/max でもない。
  中央の状態? x0+x1 が一定 (2+5=3+4=7) のペアの選び方か。次: この1点だけを小サイズで割れば完成
