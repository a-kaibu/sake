# GDI の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## 測定済みの GDI 規則 (2026-02 セッション群で確定・コミットに分散)

- TransparentBlt/StretchBlt 拡大: 中央サンプル floor((2x+1)·sw/(2·dw))。StretchBlt 縮小: BLACKONWHITE=AND・WHITEONBLACK=OR・COLORONCOLOR=中央1画素・HALFTONE=端点写像 x·(sw−1)/(dw−1)
- PlgBlt: 逆アフィンを整数の有理数演算で (床への除算 floor_div、clippy の浮動小数点禁止を回避)
- GradientFill: 16bit 道は切り捨て補間、8bit は上位バイト。番号検査は off-by-one で寛容 (>nvertices でのみ FALSE)
- LineTo: 終点を含まない・位置は終点へ・浅い線は主軸に進め、従軸は有理数の位置を絶対の座標で真ん中ちょうどを下に丸める (ceil(v−1/2))。ROP2=0 は白。CreatePen の破線の消灯は OPAQUE で背景、ExtCreatePen/PS_ALTERNATE の消灯は塗らない
- PolyBezier/PolyBezierTo: 曲線は 28.4 固定小数点の hybrid forward differencing で平坦化し、頂点の間は grid intersect quantization (画素の菱形を横切るか、終点の菱形は外す) の化粧線で結ぶ。PolyBezier は 3n+1 個、PolyBezierTo は 3n 個の点が要る。
- Rectangle: 逆転は正規化。塗りは [l, r−1)×[t, b−1) で右と下の縁を除き、枠は角を結ぶ閉じた折れ線。PS_NULL では左と上の縁にブラシが残る
- Polygon の塗り: 走査線は整数の行 y。辺は min(y1,y2)≦y<max(y1,y2) で数え、x は [ceil(lo), ceil(hi)) — ちょうどの右端は外す
- FillRect は逆転を正規化、FrameRect は逆転で FALSE・何も描かない、InvertRect は正規化
- 実機測定の手順: このマシン自体が Windows 実機。sake-testkit でビルド後に  を直接実行するだけ (終了コード 42 が正常)。ssh は要らない
- プローブ定式: 位置符号 0x40+x・bottom-up DIB の device 行 0 は memory 行 height−1・登録4箇所+def+空golden・実機測定が唯一の権威 (kikizake golden は別マシンでズレることがある)

## 悪いポインタの規則 (membad プローブ・guest/gdibadptr.golden で三者一致)

矩形や点の入力に NULL・野性 (小さい番地)・頁の縁またぎを渡したときの実機の挙動。API ごとに違うので一族だからといって一律に推論しない:

- FrameRect・InvertRect・CreateRectRgnIndirect は矩形の語を **+0xc (4 語目) から読む** — NULL は +0xc・1 は +0xd・縁またぎは +0xc の語が届く最初の不通のバイトで access violation (0xc0000005)。残りの語の順序は未測定
- ExtCreateRegion は RGNDATAHEADER を **+8 (nCount) から読む** (野性なら +8・縁またぎなら +8 の語の届く不通のバイトで AV)。NULL のデータは ERROR_INVALID_PARAMETER で 0 (読む前に検証)
- RectVisible は読めない矩形を SEH で保護して FALSE — エラーも変わらない (AV する API と graceful な API が混在する)
- Polygon・PolylineTo・CreatePolygonRgn は読めない点の列 (NULL・野性・縁のどれでも) をエラーを変えずに FALSE/0 とする

## GDI の ArcTo (gdiarc.golden で確定)

- 終了位置は、終点方向と「右下端を含まない楕円」の交点を床で整数化したもの。方向ベクトルの中心は整数中心 `(left+幅÷2, top+高さ÷2)`、楕円の中心は半画素 `(left+right−1)/2` という混合規則。角方向 `(18,2)` は `(14,4)`、真横は `(17,9)`、真上は `(9,2)`。
- 接続線は通常の整数 LineTo ではなく、径と楕円の交点を半画素の精度で追う。中心に由来する半画素は残し、それ以外は最も近い整数へ寄せ、真ん中ちょうどは通常の線と反対側へ丸める。
- 同じ始点と終点では、箱に内接する楕円全体を箱の中で対称に走査する。偶数幅・偶数高さでは中心が半画素なので、外周は上下左右に対称。
- 奇数の高さの下端では、Zingl 型の走査が連続する楕円の外側へ 1 画素はみ出すことがあり、実機は径と楕円の交点を丸めた画素を端に使う。

## テキスト計測 (gditext.golden で確定)

- 既定フォント (SYSTEM_FONT) の計測: 高さ 18・上がり 16・下がり 2・内行間 0・外行間 2・平均幅 8・最大幅 16・太さ 400。TEXTMETRICA は実機では 53 バイトだけ書く (56 バイト構造体の末尾 padding は残る)。残りの LONG は overhang 0・digitized aspect 96/96、BYTE は first 0x20・last 0xff・default 0x80・break 0x20・italic/underline/strike 0・pitch 1・charset 0x80
- GetTextExtentPoint32A: 幅は ASCII 95 文字の実測表 (crates/sake/src/win/gdi32/text/metrics.rs WIDTHS) の和、高さは空でなければ 18。ASCII 外と既定外フォントは unsupported — 日本語ゲームの文字列はここで止まるので、cp932 の幅の測定が次の課題
- GetTextExtentExPointA: fit/lpDx は ANSI 版ではバイト単位。cp932 の 2 バイト文字は両バイトに同じ累積幅。fit NULL なら maxwidth を無視する。lead byte に続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ済み)
- 実機では NULL の文字列を渡すとクラッシュする (プローブから外した)
- SetTextAlign は値を確かめず覚えて前の値を返す。GetCurrentObject は選べない種類 (領域 8 など) に 0 を返す (unsupported ではない)
- SetPaletteEntries はパレットの終わりまでに収まった数を返す

## 楕円・弧と kikizake の lines の一致

Ellipse は枠とペンつきの塗りがパスの 4 つのベジェ + HFD + GIQ で幅・高さ 1..40 の実機掃引と一致し、PS_NULL の塗りも同じ範囲の実測表で一致する。kikizake lines の細いペンでは line/ROP2/style/rectangle/ellipse/roundrect/arc/pie/chord/arcto/polygon/fillrect/framerect/invertrect の各系列が全件一致する (roundrect/arc 系は win32k の float32 の角度とベジェ + HFD + GIQ の移植)。random 系列を含む lines.txt 673 ケースは全件一致する (太いペンと PS_INSIDEFRAME も実装済み)。6.5 画素以上の幾何ペンは実機と照らしていない。
Arc/Chord/Pie/ArcTo は guest/gdiarc.golden の実機測定と三者一致する。径の角度は win32k の float32 の arctan 表、弧は円の象限ベジェを 28.4 固定小数点へ写して HFD で平坦化し、枠は GIQ、中は 28.4 の走査線。ArcDirection の反転と ArcTo の接続線・最終位置も実機掃引と一致する。

## RoundRect の測定済みデータ

guest/gdiround.golden の 3 ケースは三者一致。さらに角 1..40 x 1..40 の 1600 件の枠掃引 (`target/kz/rrv2-real.txt`) と、44x44 固定箱の掃引 (`rr4-real.txt`)、`rrc2-real.txt` が全件 byte 完全一致。規則は win32k の `NtGdiRoundRect` の移植: 角の直径を矩形の幅・高さに対する比へ換算して 1 に制限し、楕円の半軸を float32 で縮めて最も近い 28.4 固定小数点へ丸め、4 つの象限ベジェと直線でパスを作って HFD/GIQ/走査線で描く。null.dc=FALSE、角 0x0 は TRUE (直矩形になる)。

## 楕円領域 (CreateEllipticRgn)

幅と高さが 1 から 40 の行ごとの区間は、このマシンの実機掃引 (`target/kz/ellsweep40-real.txt` から生成) を
`crates/sake/src/win/gdi32/regions/elliptic40.hex` の packed hex 表に写して実装済み。1 から 16 は kikizake の実機オラクルとも一致する。
`guest/gdiellrgn.golden` の代表的な大きさと三者一致する。41 以上の幅と高さは実機未測定で、整数の楕円式による近似。
Windows は Wine の Zingl アルゴリズムとは違う走査をするので、大きいサイズを確かめるときは実機プローブを増やすこと。
Ellipse の枠とペンつきの塗りは表ではなく、パスの Ellipse の 4 つのベジェを HFD で平坦化して GIQ の線でなぞる規則。
ペンつきの塗りは先に平坦化した形を 28.4 の走査線で塗ってから輪郭を引く。この規則は幅・高さ 1..40 の全掃引で実機と一致した。

## メモリフォント/TextOut の確定済みの規則

- TextOutA/ExtTextOutA のメモリフォント描画、高さ 0 の既定の大きさ、cmap の形式 12 の抜け、合成斜体のドロップアウト、GetGlyphOutlineA (GGO_BITMAP) は実装済みで三者一致。
- 高さ 0 は em の高さ 18。どの upm でも ppem は 18 で、tmHeight は上がりと下がりをそれぞれ丸めて足す (セルを丸めるのではない)。
- GetGlyphOutlineA: MAT2 が NULL だと実機は GDI_ERROR。FIXED (16.16) の単位行列 {0x10000, 0, 0, 0x10000} が要る。黒い箱は上がりと下がりの範囲の行、ビットマップは上から下で行は DWORD 揃え、原点は (x0, 範囲の最後の行+1)。
- 罠: apis.toml の挿入は最初の `[[api]]` の前に書くと散文ヘッダを壊す — エントリは名前順で最初の実エントリの前に。
- 罠: LOGFONT の負の高さは u32 のビット列 — `i32::from_le_bytes(v.to_le_bytes())` でビットキャストする (try_from は失敗する)。
- 罠: sake-testkit のビルドのハッシュのディレクトリはソースが変わると変わる。決め打ちのパスで exe を写すと古いバイナリで測定してしまう。mtime で最新を選ぶこと。
- memfont の文字は ASCII (0x20-0x7E) と SHIFTJIS_CHARSET の cp932 に対応。cp932 は cmap の advance を使い、不正な単位は置き換え文字の幅、GetCharWidth32A の 16 bit 番号は lead byte が上位バイト。ExtentEx の累積幅はバイト番号で 2 バイト文字の両方に同じ幅が入る。cp932 のカバレッジを持つフォントの AddFontMemResourceEx の数は 2。
- 不正な cp932 単位は Windows の cp932 変換で U+30FB になり、TextExtent 幅は glyph 0 ではなく font linking 側の hinted な幅。正負の高さ 1..256 と太さ 400/700 を実機で測り、crates/sake/src/win/gdi32/text/metrics.rs の表にした。太字は常に +1、高さ 0 は -18 と同じ。257 以上は未測定で 256 の幅の比による近似。生の実測は target/memfont-link-sweep-256.txt / target/memfont-link-sweep-neg256.txt。

## 斜体のドロップアウト

合成斜体の走査変換は TrueType の simple dropout control の規則 3 で実機と一致する:

- 画素の真ん中が辺を含めて平行四辺形に入れば灯す (基本)
- 走査線が画素の真ん中を外す行: 両方の交差が同じ中心間の線分に入るなら**左の画素**を灯す
- 列の中心を結ぶ垂直線分に輪郭との両方の交点が入れば (両端が灯っていないとき) **下の画素**を灯す
- 太字の合成はドロップアウトの画素にも及ぶ。斜体は前進幅を変えず、太字は +1

"ABab" の太字斜体 (高さ 16) が画素単位で完全一致し、高さ 16/24 の単体文字の孤立測定とも
ほぼ一致 (target/gditalic-measure.txt)。既知の未解明は 1 件だけ: i24.B の垂直ドロップアウトで
実機は下ではなく上の画素を灯す (smart dropout control の中点規則に近い挙動) — 高さ 24 の
特定の幾何でのみ出る。反復用の Python 検証系は target/slantms.py と target/slantfull.py。

## GDI lines ベンチマークの残り規則 (2026-02 測定)

- kikizake `cases/lines.txt` 673 ケースは、このマシンで同じ executor を動かした実機出力と sake の出力が byte 完全一致する。
  検証は target/kz/build-full.sh の `kikizake_full-32.exe` と `full-real.txt` / `full-sake.txt`。
- 太いペン (6.5 画素未満) は 28.4 固定小数点の Hobby pen を使う。開いた折れ線は始点キャップ、
  右側、終点キャップ、左側の順に輪郭を組み立て、WINDING で塗る。側線は drawVertices と
  半画素格子の flat vector、丸いキャップ/ジョインは pen の頂点たどり、四角キャップは半幅の延長、
  マイターは側線の交点と限度の検査。零長さ線では整数画素に置く頂点を 1/16 画素だけ内側へ寄せる。
- PS_INSIDEFRAME の Rectangle は、幅・高さがペンの太さと違う限り外側から太さだけ入った直角の帯。
  幅か高さがちょうど太さで中心線が潰れると、残った方向へ平らな端の太い線 (中心線は半幅をそのまま
  引くので奇数幅では半画素の座標)。両方ともちょうどなら中心の丸いペンの点。中は太さだけ入った矩形。
  幅 1..6 × 高さ 1..12 × ペン 1..6 の 864 通りは target/kz/insidesweep-cases.txt で実機と一致する。
- 図形の中のブラシは PatBlt の PATCOPY ではなく DC の ROP2 で混ぜる。R2_NOP では初期化した
  DIB の内容が残る。Rectangle は枠があるとき内側だけ、PS_NULL では左と上の縁まで塗る。
- 白黒だけの 1 bpp 色表では色を近い方へ寄せない。ちょうど白だけが 1 で、白でない色は 0。
- 領域やパスの走査で 16 bpp の面を R2_NOTCOPYPEN で塗るときだけ、偶数 x はブラシの画素を
  反転し、奇数 x は白になる。Rectangle の矩形の塗りにはこの規則は無い。32 bpp では全画素に
  COLORREF を反転した色が入る。probe は target/kz/rop4probe-real.txt と rop4shapes-real.txt。
- Polygon の領域の走査は有理数の交点を毎行求めるのではなく、X11 型の整数 Bresenham の
  active edge table。kikizake の GDI.RGN.POLYSCAN の規則どおり。sake 側も同じ整数走査にした。

## 資源のビットマップ LoadBitmapA (loadbitmap.golden、英語版 Windows)

- 中身の詰めた DIB を画面と同じ 32 ビットの装置のビットマップにする。上から下の DIB は NULL (最後のエラーは変えない)
- 色表は biClrUsed (0 なら 2^ビット数) の項目 (CORE は 2^ビット数)。画素は色表の後から読み、資源の外のメモリも読む
- 5・6 ビットのチャンネルは上のビットを繰り返し、10 ビットの BI_BITFIELDS は上の 8 ビット
- 32 ビットの BI_RGB の上の 8 ビットは装置のビットマップに残り GetBitmapBits で読める
- RLE は biSizeImage バイトの符号を読み、書かれない画素は黒


## CreateDCA の表示の装置 (guest/createdc.golden)

- CreateDCA("DISPLAY" か "display", NULL, NULL, NULL) は画面と同じ能力の、GetDC(NULL) と別の DC。GetObjectType は
  OBJ_DC (3)。知らない装置の名前 ("SAKEDRV") は NULL。どちらも最後のエラーは変えない。
- ReleaseDC(NULL, その DC) は 1 を返すが DC は残る (GetObjectType は 3)。その後の DeleteDC は何度でも FALSE で、最後の
  エラーは変えない。
- ReleaseDC の前の DeleteDC は TRUE。消した後も GetObjectType は 3 を返し、ReleaseDC(NULL, ..) は 0 と
  ERROR_DC_NOT_FOUND (1425)。

## ファイルのフォント AddFontResourceExA・RemoveFontResourceExA (fontfile.golden、英語版 Windows、2026-12-20)

- 無いファイルの名前 ("Inconsolata_gt.ttf"、Liar-soft のゲームが起動で呼ぶ) は、旗 FR_PRIVATE (0x10) でも 0 でも登録が 0 で最後のエラーは ERROR_FILE_NOT_FOUND (2)。外すのも 0 と 2。sake は実装済み (gdi32/text/fontfile.rs)。
- あるファイル (guest/gdifont.c の小さい TrueType をファイルに書いたもの、cp932 のカバレッジあり) を FR_PRIVATE で登録すると 2 を返し、最後のエラーは SetLastError(1234) の後でも 2 になる。二度目も 2。外すと 1・1 (登録の数だけ)、三度目は 0。最後のエラーは外す各呼び出しの前に設定しなかったので、外すときに変えるかは分からない。sake はファイルの中身を関数の中で読めないので、あるファイルは `FileFontRegistration` で止める (この測定は golden から外した)。

## 機械のフォント msgothic.ttc (guest/sysfont.golden、Windows 実機 808 と CI の Windows、2026-12-20)

MS PGothic・MS Gothic・MS UI Gothic を高さ -10・-11・-12・-13・-14・-16・-20・-24・12・16 で選んだ 31 組 (SHIFTJIS_CHARSET を含む) の全てで:

- 正の高さも負の高さも em の画素の数 (三つの面は usWinAscent + usWinDescent = unitsPerEm = 256)。
- 送り幅は hmtx の advanceWidth を (値 × 大きさ + 128) / 256 にした値 (埋め込みビットマップの送り幅ではない: -12 の 52 の英字の和はビットマップでは 340、Windows は 338)。GetCharWidth32A (0x20-0x7E) と GetTextExtentPoint32A は全て一致。
- tmHeight = 大きさ、tmAscent = usWinAscent (220) を同じく丸めた値、tmDescent は残り、内と外の行間は 0。
- tmAveCharWidth は xAvgCharWidth (PGothic・UI 107、Gothic 128)、tmMaxCharWidth は head の xMax - xMin (505) を同じく丸めた値。
- tmWeight 400、overhang 0、縦横比 96・96。文字は First 0・Last 0xFF・Default 1・Break 2 (usFirstCharIndex 0、usLastCharIndex 65518)。
- tmPitchAndFamily は可変の PGothic・UI 0x27、等幅 (post.isFixedPitch) の Gothic 0x36 (PANOSE 2・11)。tmCharSet は頼んだ文字集合 (0 と 0x80)。
- GetTextFaceA は英語の名前 (MS PGothic 0xa・MS Gothic 9・MS UI Gothic 0xc)。
- 太字 (-12、700) は全ての送り幅・平均・最大に +1、tmWeight 700 (sake は合成を断る)。ABC の幅 (例 PGothic -10 の 'f' は A 0・B 4・C -1) は 808 で一度測ったが golden には入れていない。


## CreateFontIndirectW と日本語の名前の機械のフォント (guest/fontw.ja-golden、808 の日本語版 Windows、2026-12-21)

- LOGFONTW の名前は最初の NUL までを既定の ANSI コードページ (932) のバイトにして覚える。GetObjectA は 32 バイトを超える部分を切り、32 バイトちょうどなら NUL 無しで返す (ascii32、全角 16 文字の wide16)。ASCII 31 文字は NUL つき。
- NULL は NULL で、最後のエラーは変えない。
- 名前の前の 28 バイト (高さ -19、太さ 400、文字集合 0x80、出力の精度 7、ピッチ 1) はそのまま。
- 日本語の名前 ＭＳ ゴシック で選ぶと GetTextFaceA はその 932 のバイト 13 バイトを返す (英語の名前で選べば英語の名前、guest/sysfont.golden)。GetTextMetricsA は 19 画素の MS Gothic (高さ 0x13・上がり 0x10・平均の幅 0x0a・文字集合 0x80)。

## ファイルのフォントの登録と GetTextMetricsW (guest/fontfilew.ja-golden、808 の日本語版 Windows、2026-12-21)

- AddFontResourceExW(L"kzfont.ttf", FR_PRIVATE, NULL) (今のディレクトリのファイル、OS/2 に cp932 のカバレッジ) は 2 を返し、成功しても最後のエラーを ERROR_FILE_NOT_FOUND にする。登録したフォントは族の名前で選べる (GetTextFaceA は族の名前)。
- RemoveFontResourceExW は登録の数だけ TRUE、残りが無ければ 0。どちらも最後のエラーは ERROR_FILE_NOT_FOUND。
- GetTextMetricsW は padding まで 60 バイトを書く。LONG は GetTextMetricsA と同じ規則。登録したフォントで太さ 0 を頼むと usWeightClass (400)。
- 文字: ＭＳ ゴシック (OS/2 の最初 0・最後 0xFFEE) は 0・0xFFEE・0xFF65・2、kz (0x20・0xFF6B) は 0x20・0xFF6B・0xFF65・0x20 (どちらも SHIFTJIS_CHARSET を頼んだとき)。
- 形: ＭＳ ゴシック 0x36、kz (PANOSE 2・0、post の等幅) 0x06。
- GetGlyphOutlineW (GGO_METRICS・GGO_BITMAP・GGO_GRAY8_BITMAP) も同じ実行で測った (sake では未だ比べていない)。19 画素の ＭＳ ゴシック の GGO_BITMAP は埋め込みのビットマップの形 (A は黒箱 7×14) で、GGO_GRAY8_BITMAP は輪郭 (10×15) から。生の出力は project files の sake-gold/fontfilew-808.txt (SHA-256 3adcdb2d…)。

## 写像の形・中間調のパレット・DIB_PAL_COLORS の DIB セクション (guest/mapmode.golden・halftone.golden・dibpal.golden、808、2026-12-20)

- SetMapMode(MM_TEXT) は前の形 1 を返す。形 0 と 9 は 0 で、形も最後のエラーも変えない (画面の DC と互換のメモリの DC で同じ)。NULL の DC は SetMapMode・GetMapMode とも 0 と ERROR_INVALID_PARAMETER (87。他の属性の関数の 6 と違う)。形 2 から 8 は測っていない。
- CreateHalftonePalette は画面の DC と NULL で同じ 256 項目 (GetObjectA は 2 を返して数 0x100)。0 から 9 と 246 から 255 は旗 0 の既定の 20 色、他は旗 PC_NOCOLLAPSE (4)。最後のエラーは変えない。
- CreateDIBSection の DIB_PAL_COLORS は 16・24・32 ビット (色表は無い) なら DIB_RGB_COLORS と同じに作る。使い方 2 は *ppvBits へ NULL を書き、ERROR_INVALID_PARAMETER で NULL。
- GetObjectA(DIB, 84): DIBSECTION を書いて 84。BITMAPINFOHEADER は大きさ 40・幅・正の高さ・planes 1・ビット数・圧縮・行の幅と高さの積・色の数 0。作るときの解像度 (0x111・0x222) と重要な色の数 (0x33) は写さず 0。16 ビットは BI_RGB で作っても BI_BITFIELDS (3) と 5-5-5 のマスク。dshSection は NULL、dsOffset は 0。

## EnumFontFamiliesA (guest/fontfam.ja-golden、808、2026-12-21、体験版 f5b8)

- 名前 NULL: EnumFontFamiliesExA(DEFAULT_CHARSET、空の名前) の書体ごとの最初の行を同じ順に渡す (808 で 418 書体)。加えて、Ex の列挙に無い置き換えの名前 (Arabic Transparent・Arial Baltic・Arial CE・Arial CYR・Arial Greek・Arial TUR、Courier New と Times New Roman の Baltic・CE・CYR・Greek・TUR) を元の書体の直後に、その文字集合の元の行の名前だけを替えて渡す (Arabic Transparent は文字集合 0)。全部で 434 回。
- 名前 "Arial": 形 (Regular・Bold・Bold Italic・Italic) ごとに文字集合 0 の行、続けて 6 つの置き換えの名前の行 (28 回)。"ARIAL" も同じ数。空の名前と無い名前は呼ばずに 1。
- 呼び戻しの 0 で止めて 0、他の答え (5) はそのまま返す。最後のエラーは変えない。メモリ DC と画面の DC で同じ。
- 808 のメイリオと Meiryo UI の ntmFlags は 0x40 (前に guest/fontenum.932.txt を取った PC は 0x240040)。fontenum.932.txt はこの 36 行を 808 の値にして、808 の出力と同じバイト列にした。

## ExtCreateRegion (guest/gdiclip.golden の err 系列とアドホックの xform プローブ、このマシンで測定、2026-02)

- 数の足りない呼び出し (count < 32 + nCount*16)・count 0・data NULL はすべて ERROR_INVALID_PARAMETER (87) で 0。
  成功すれば最後のエラーは変えない。
- xform の角変換は**未解明の深井戸** — アドホックのプローブ (矩形 (3,4,7,9) の RGNDATA に各種の行列) で
  単純な規則が全部反証された:
  - 正の半画素移動 (+0.5) は角の半を**上**に丸めるが、負の半画素移動 (-0.5) は同じ角の値でも**下**に丸める
    (例: 3.5 は +0.5 移動なら 4・-0.5 移動なら 3 — 値だけで決まる丸めではない)。拡大縮小だけの半端は上。
  - 半画素の縮小+移動 (0.5x+0.5) でちょうど整数に写る角 (2.0・4.0) は 1 つ**上に**ずれる (3・5) —
    整数の移動だけの変換ではずれない。
  - 斜め (rot45) は階段状の領域になるが、走査の規則は polygon_rows_scaled の 1/16 走査のどの
    半画素シフト (-8・0・+8) とも一致しない。正の移動は +8・負の移動は -8 のシフトと合う見え方で、
    移動の方向に走査の標本が引きずられる可能性がある。
  - 規則の確定には win32k の逆アセンブリか系統だった掃引が要る。参照実装 (round_half_up) は
    負の移動で実機と合わないことが確定している。

  生データ (矩形 (3,4,7,9) の RGNDATA・出力は領域の矩形の並び。0x3f800000=1.0f・0x3f000000=0.5f・
  0xbf000000=-0.5f・0x3fc00000=1.5f・0xbfc00000=-1.5f・0x3e800000=0.25f・0xbe800000=-0.25f・
  0x40000000=2.0f・0xbf800000=-1.0f・0x3f400000=0.75f・0x3f3504f3=cos45):

    xf.move   (+10,+20)        → (13,24,17,29)     整数の移動はそのまま
    xf.moveh  (+0.5,+0.5)      → (4,5,8,10)        半は上 (3.5→4・7.5→8)
    xf.movenh (-0.5,-0.5)      → (2,3,6,8)         半は下 (2.5→2・6.5→6) — round_half_up と矛盾
    xf.moveq  (+0.25,+0.25)    → (3,4,7,9)         .25 は下 (普通の最近接)
    xf.scale2 (2x)             → (6,8,14,18)
    xf.scaleh (0.5x)           → (2,2,4,5)         半は上 (1.5→2・3.5→4・4.5→5)
    xf.scale15 (1.5x)          → (5,6,11,14)       半は上 (4.5→5・10.5→11)
    xf.rot90  (0,1,-1,0)       → (-9,3,-4,7)       軸平行の回転は正確
    xf.flipx  (-1,0,0,1)       → (-7,4,-3,9)
    xf.rot45                   → (-1,6,0,7)(-2,7,1,8)(-3,8,2,9)(-4,9,1,10)(-2,10,0,11) — 階段
    xf.shear  (1,0,0.5,1)      → (5,4,9,5)(6,5,10,6)(7,6,11,8)(8,8,12,9) — 階段
    xf.zero                    → 0 個の矩形 (ハンドルはできる)
    xh.neghalf 矩形(4,5,8,10) (-0.5,-0.5) → (3,4,7,9)  半は下 — 角の値は xf.moveh と同じなのに逆
    xh.poshalf 矩形(2,3,6,8) (+0.5,+0.5)  → (3,4,7,9)  半は上 — 角の値は xf.movenh と同じなのに逆
    xh.negx   x だけ -0.5      → (3,5,7,10)        x だけ半は下
    xh.negy   y だけ -0.5      → (4,4,8,9)         y だけ半は下
    xh.pos15  (+1.5,+1.5)      → (6,7,10,12)       半は上
    xh.neg15  (-1.5,-1.5)      → (2,3,6,8)         半は下
    xh.negq   (-0.25,-0.25)    → (4,5,8,10)        .75 は上 (普通の最近接)
    xm.hh     (0.5x, +0.5)     → (3,3,5,6)         角は x 2.0/4.0・y 2.5/5.0 — 整数が 1 つ上にずれる
    xm.hq     (0.5x, +0.75)    → (3,3,5,6)         角は x 2.25/4.25 — xm.hh と同じ出力
    xm.hnh    (0.5x, -0.5)     → (1,1,3,4)         角は x 1.0/3.0・y 1.5/4.0 — 整数はずれない
    xm.fliph  (-0.5x)          → (-3,-4,-1,-2)     負の角の半は絶対値で下 (-1.5→-1・-3.5→-3)
    xm.flipmh (-1x, +0.5)      → (-6,-8,-2,-3)
    xm.flipmnh (-1x, -0.5)     → (-8,-10,-4,-5)
    xm.2h     (2x, +0.5)       → (7,9,15,19)       半は上
    xm.2nh    (2x, -0.5)       → (5,7,13,17)       半は下

  反証済みの規則: round_half_up (負の移動で不合)・round_half_down (正で不合)・nearest-even
  (3.5 が両方向に丸まるので不合)・画素中心の標本化 (xm.hh の厳密な内部の画素が外れるので不合)・
  polygon_rows_scaled の 1/16 走査の半画素シフト -8・0・+8 (rot45 の幅が全部不合 — 行の位置は
  shift 0 で合うが x の幅が上行きの行で狭い)。残る手がかり: 半の倒れは移動の方向に従う
  (正なら上・負なら下)・整数に写る角は半端な行列のときだけずれる。

## 白黒のビットマップへのブラシ (guest/devbitmap.golden の sm・hm 系列、このマシンで測定、2026-02)

- 単色のブラシは輝度の 8x8 秩序ディザ: 輝度は (赤x77 + 緑x151 + 青x28) / 256 の切り捨てで、
  画素 (x, y) は輝度が 4xBAYER[y][x] + 3 以上なら白 (sm.g03/g07/g40/gfc の縁の灰色と
  sm.red/green/blue/yellow/magenta の原色で行列の位置ごとに確かめた)
- 網かけのブラシは前景・背景とも赤・緑・青の平均の明るさが 0x80 以上なら白の snap
  (hm.horz_red/green は線が黒・hm.cross_white は全面白) — ディザにはならない
- ビットマップのブラシは画素ごとの snap ではなく halftone のパイプラインのディザ:
  行ごとに赤・緑・青・白の 8x8 のブラシを塗ると、白は全面白・青は行 3 で 8888・
  緑は 5555/baba の行が混じる網かけ (実機の生のビット: ffffffff 0000 8888 5555 baba 4444 aaaa
  — 下から上の行順で赤 0000/8888・緑 5555/baba・青 4444/aaaa 相当)。単色ブラシの
  BAYER 規則でも画素ごとの snap でも説明できない — halftone のパイプラインは
  別の大きい機構で、BitmapBrushToMono は unsupported のままにしてある
## 破線のペンの位相 (guest/gdidash.golden、このマシンで測定、2026-02)

PS_DASH (18 点灯・6 消灯) の黒いペン・TRANSPARENT の背景で、白い面に引いて画素を写した縦断プローブで確定。
参照実装 (kzwork) の「位相は常に 0」「弧は実線」はどちらも実機と合わない — 測定が覆した。

- 位相は DC が持つ: LineTo は前の終わりの位相に続き、終わりの位相 (始まり + 画素数) を書き戻す。
  MoveToEx は位相を 0 に戻す (chain/chainmove — 5 画素進めた後の 43 画素で位相 5 の位置から
  点灯が始まり、MoveToEx を挟むと 0 に戻る)
- 消灯の画素は背景が OPAQUE なら背景の色で塗る (kikizake lines の style-* と同じ規則)
- Polyline は位相 0 から始まり、頂点をまたいで連続し、終わりの位相を DC に書き戻す
  (plbase/plturn/plcont — DC の位相 4 の後でも 0 から。pladv — 23 画素消費の後の LineTo が
  位相 23 から始まる)
- PolylineTo は DC の位相に続き、終わりを書き戻す (pltstart — 位相 4 から始まる。
  pltback — 24 画素で位相が一周して戻る)
- Polygon の枠は最初の頂点で位相 0 から始まり、閉じる辺まで一周して終わりを書き戻す (pgloop/pgadv)
- Rectangle の枠は右上の角から位相 0 で反時計回り (上辺を左へ・左辺を下へ・下辺を右へ・右辺を上へ) に
  一周し、角は一度だけ数える。位相は幅にだけ依存し位置と高さに無関係で、DC へは書き戻さない
  (rect/rectadv — 幅 32 で上辺の左端の位相は 31、18 点灯に収まる)
- 弧 (Arc・Chord) も破線になる — 実線にしない。位相は DC に関わらず 0 から弧の画素の列に沿って
  進み、終わりを DC に書き戻す (arczero ≡ arcstart — DC の位相 4 の後でも同じ。arcback —
  弧だけの画素数 35 ≡ 11 (mod 24) の位相から後の LineTo が始まる。書き戻しは加算ではなく上書き)
- 破線の画素の列挙は幾何の向き (始点から終点) — 走査線順の画素の列を線分の向きに合わせて
  並べ直してから位相を当てる。当てないと点灯の総数は合っても分布がずれる
- ExtCreatePen のペンと PS_ALTERNATE は消灯を背景で塗らない。CreatePen の 1-4 (DASH・DOT・
  DASHDOT・DASHDOTDOT) だけが OPAQUE の背景で塗る (membad プローブの測定どおり)
