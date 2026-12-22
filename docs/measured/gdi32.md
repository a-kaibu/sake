# GDI の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## CreateDCA の表示の装置 (guest/createdc.golden)

- CreateDCA("DISPLAY" か "display", NULL, NULL, NULL) は画面と同じ能力の、GetDC(NULL) と別の DC。GetObjectType は
  OBJ_DC (3)。知らない装置の名前 ("SAKEDRV") は NULL。どちらも最後のエラーは変えない。
- ReleaseDC(NULL, その DC) は 1 を返すが DC は残る (GetObjectType は 3)。その後の DeleteDC は何度でも FALSE で、最後の
  エラーは変えない。
- ReleaseDC の前の DeleteDC は TRUE。消した後も GetObjectType は 3 を返し、ReleaseDC(NULL, ..) は 0 と
  ERROR_DC_NOT_FOUND (1425)。

## CreateDIBitmap と GetDIBits (guest/ddbbits・dibpad.golden、808、2026-12-21、体験版 b502)

- CreateDIBitmap は、元の深さと行の向きによらず画面と同じ 32 ビットの装置のビットマップを作る。GetObjectA の大きさは 0x18 で画素の番地は無い。最後のエラーは変えない。
- 読み返しは下から上へ並ぶ 32 ビット。24 ビットなどから作った画素の上の 8 ビットは 0、32 ビットの DIB から作れば渡した値のまま。
- GetDIBits は行の末尾の余白と最後のバイトの使わないビットを 0 にする。

## CreateFontIndirectW と日本語の名前の機械のフォント (guest/fontw.ja-golden、808 の日本語版 Windows、2026-12-21)

- LOGFONTW の名前は最初の NUL までを既定の ANSI コードページ (932) のバイトにして覚える。GetObjectA は 32 バイトを超える部分を切り、32 バイトちょうどなら NUL 無しで返す (ascii32、全角 16 文字の wide16)。ASCII 31 文字は NUL つき。
- NULL は NULL で、最後のエラーは変えない。
- 名前の前の 28 バイト (高さ -19、太さ 400、文字集合 0x80、出力の精度 7、ピッチ 1) はそのまま。
- 日本語の名前 ＭＳ ゴシック で選ぶと GetTextFaceA はその 932 のバイト 13 バイトを返す (英語の名前で選べば英語の名前、guest/sysfont.golden)。GetTextMetricsA は 19 画素の MS Gothic (高さ 0x13・上がり 0x10・平均の幅 0x0a・文字集合 0x80)。

## CreateICA (guest/createic.golden、808、2026-12-21、体験版 b502)

- "DISPLAY" の能力と GetObjectType は CreateDCA の DC と同じ。DeleteDC は TRUE、二度目は FALSE で最後のエラーは変えない。
- ReleaseDC(NULL, その DC) は消す前から 0 で ERROR_DC_NOT_FOUND (CreateDCA の DC と違う)。

## EnumFontFamiliesA (guest/fontfam.ja-golden、808、2026-12-21、体験版 f5b8)

- 一覧に出すのは、測った書体のうち機械に有るもの: sake は受け取ったフォントのファイルに面の有る書体だけを、測った順のまま渡す (`sake::run::FontList::Supplied`)。Windows も一覧に出した書体は必ず選べる。測った機械の出力と比べる試験だけが、その機械の一覧の全て (`FontList::Measured`) を使う。
- 名前 NULL: EnumFontFamiliesExA(DEFAULT_CHARSET、空の名前) の書体ごとの最初の行を同じ順に渡す (808 で 418 書体)。加えて、Ex の列挙に無い置き換えの名前 (Arabic Transparent・Arial Baltic・Arial CE・Arial CYR・Arial Greek・Arial TUR、Courier New と Times New Roman の Baltic・CE・CYR・Greek・TUR) を元の書体の直後に、その文字集合の元の行の名前だけを替えて渡す (Arabic Transparent は文字集合 0)。全部で 434 回。
- 名前 "Arial": 形 (Regular・Bold・Bold Italic・Italic) ごとに文字集合 0 の行、続けて 6 つの置き換えの名前の行 (28 回)。"ARIAL" も同じ数。空の名前と無い名前は呼ばずに 1。
- 呼び戻しの 0 で止めて 0、他の答え (5) はそのまま返す。最後のエラーは変えない。メモリ DC と画面の DC で同じ。
- 808 のメイリオと Meiryo UI の ntmFlags は 0x40 (前に guest/fontenum.932.txt を取った PC は 0x240040)。fontenum.932.txt はこの 36 行を 808 の値にして、808 の出力と同じバイト列にした。

## EnumFontsA (guest/fontsa.ja-golden、808、2026-12-21、体験版 c02c)

- 名前 NULL・"Arial"・"ARIAL"・""・無い名前、メモリ DC と画面の DC のどれでも、同じ引数の EnumFontFamiliesA と同じ回数 (434・28・0) を同じ順に呼び、呼び戻しの引数 (FontType、LOGFONTA の 60 バイト、TEXTMETRICA と NEWTEXTMETRICA の残り、lParam) もバイトまで同じ。答え・止め方 (0 で止めて 0)・他の答え (5)・最後のエラー (変えない) も同じ。
- 書体名の NUL より後ろ (LOGFONTA の 32..59 バイト目) は実機が前の中身 (アドレスに見える値) を残し、実行ごとに違う。TEXTMETRICA の詰め物 (53..55) と合わせて 0 にして比べた。sake はどちらも 0 を書く。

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

## GDI の ArcTo (gdiarc.golden で確定)

- 終了位置は、終点方向と「右下端を含まない楕円」の交点を床で整数化したもの。方向ベクトルの中心は整数中心 `(left+幅÷2, top+高さ÷2)`、楕円の中心は半画素 `(left+right−1)/2` という混合規則。角方向 `(18,2)` は `(14,4)`、真横は `(17,9)`、真上は `(9,2)`。
- 接続線は通常の整数 LineTo ではなく、径と楕円の交点を半画素の精度で追う。中心に由来する半画素は残し、それ以外は最も近い整数へ寄せ、真ん中ちょうどは通常の線と反対側へ丸める。
- 同じ始点と終点では、箱に内接する楕円全体を箱の中で対称に走査する。偶数幅・偶数高さでは中心が半画素なので、外周は上下左右に対称。
- 奇数の高さの下端では、Zingl 型の走査が連続する楕円の外側へ 1 画素はみ出すことがあり、実機は径と楕円の交点を丸めた画素を端に使う。

## GetGlyphOutlineA の文字の読み方 (guest/glyphchar.ja-golden、808 の日本語版 Windows、2026-12-22、体験版 7766)

- 文字の引数の上の 16 ビットは見ない。フォントの文字集合が SHIFTJIS_CHARSET (932 の既定の DEFAULT_CHARSET も) なら、上のバイトが 932 の先のバイトのときだけ 2 バイトの字で、他は下のバイトだけを読む (char を符号付きのまま広げた 0xFFBA は 0xBA の「ｺ」)。ANSI_CHARSET ではいつも下のバイトだけを 1252 で読む。
- 932 に無い組と先のバイトだけの字は U+30FB。後のバイトが 0 の組 (0x8100) は 0 と ERROR_INVALID_PARAMETER で、GLYPHMETRICS を書かない。
- 0 と 0x0D は進み 0 の空白。0x02・0x0C・0x7F はつないだ別のフォントの空白 (sake は LinkedFontGlyph で断る)。他の制御文字と、932 の 0x80・0xA0・0xFD から 0xFF、1252 の 0x81・0x8D・0x8F・0x90・0x9D は、面のファイルの U+FF65 のグリフ (四角)。
- 埋め込みビットマップの像の送り幅と輪郭の命令の送り幅が違う字 (18 画素の MS PGothic の「ｺ」は 10 と 9) では、gmCellIncX は輪郭の方。

## GetGlyphOutlineW と GetTextExtentPoint32W (guest/fonttrial.golden・guest/fontbold.golden・guest/glyphhash.golden・guest/glyphforms.golden・guest/glyphbits.golden、CI の Windows (windows-2025)、2026-12-21、体験版 9ecf)

- MS PGothic (msgothic.ttc) の形は、TrueType の命令を白黒の描画の向きで実行した輪郭 (sake の text/bytecode.rs) を縦横 k 倍 (GRAY2・4・8 は 2・4・8、BITMAP は 1) の標本の升目で走査変換し、画素ごとに灯った標本を数えたもの。濃さは 0 から k²。
- 細い所は SCANTYPE 1 (先端を除く) で標本を補う。列の隙間は上から順に見て、足した標本も灯りに数える (縦に隣り合う二つの隙間は上だけが埋まる。U+8956 など 13 字の 24 画素の BITMAP で分かった)。補う標本が輪郭の範囲の外になれば端の標本を灯す。
- 太さ 700 は濃さを右へ 1 画素ずらして足し、k² で止める。黒い箱も 1 画素広がる。
- GLYPHMETRICS の gmBlackBoxY と原点は行の箱 (上がりと下がり) の外を切った値で、必要な大きさと書かれる行は切らない。行は DWORD に揃える。
- 空白は必要な大きさ 0、黒い箱 1 × 1、原点 (0, 0)。バッファが NULL か大きさ 0 なら GLYPHMETRICS だけを書く。足りないバッファは何も書かずに GDI_ERROR、大きいバッファは渡した大きさの全体を書く (後ろは 0)。NULL の DC と既定のフォントは何も書かずに GDI_ERROR。最後のエラーは変えない。
- 20・24・36・48・64 画素の GRAY8 と、24 画素の GRAY2・GRAY4・BITMAP・太さ 700 は CP932 の字で全て一致する。20 画素の BITMAP は埋め込みのビットマップになるので扱わない。他の大きさと幅は次の節。
- GetTextExtentPoint32W の NULL の DC は 0 と ERROR_INVALID_PARAMETER (87) で SIZE を書かない。空でない文字列の成功の後の最後のエラーは、かなと漢字では 0、ASCII では同じ CI の Windows でも実行によって元のままか 0 (2 回の実行で分かれた)。sake はいつも 0 にする。空の文字列は変えない。

## GetOutlineTextMetricsA と EnumFontsA (guest/outlinetm.ja-golden・guest/enumfonts.ja-golden、808、2026-12-21、体験版 9ecf)

- OUTLINETEXTMETRICA は 212 バイトで、後ろに族・面・様式・全体の名前の NUL で終わる ANSI の文字列が並ぶ (既定のコードページの言語の名前)。寸法は表の値を最も近い画素 (半分は 0 から遠い方) にする。太さ 700 は合成で、fsSelection は BOLD。
- 出力先が小さいとき: 3 バイト以下は OUTLINETEXTMETRICW の大きさの下のバイトを書いてその大きさ、212 バイトまでは文字列の位置を 0 にした初めの部分を書いてその大きさ (otmSize も)、文字列だけが入らなければ otmSize 0 の構造体を書いて 0 と ERROR_CAN_NOT_COMPLETE (1003)。出力先 NULL は全体の大きさ。NULL の DC は 0 と ERROR_INVALID_HANDLE。
- EnumFontsA は EnumFontFamiliesA と同じ書体・順・答え。

## GetWindowOrgEx (guest/formstay.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 新しい DC の原点は 0, 0 で、SetWindowOrgEx の値をそのまま返す。NULL の DC か NULL の POINT は何も書かずに FALSE。どれも最後のエラーは変えない。

## RoundRect の測定済みデータ

guest/gdiround.golden の 3 ケースは三者一致。さらに角 1..40 x 1..40 の 1600 件の枠掃引 (`target/kz/rrv2-real.txt`) と、44x44 固定箱の掃引 (`rr4-real.txt`)、`rrc2-real.txt` が全件 byte 完全一致。規則は win32k の `NtGdiRoundRect` の移植: 角の直径を矩形の幅・高さに対する比へ換算して 1 に制限し、楕円の半軸を float32 で縮めて最も近い 28.4 固定小数点へ丸め、4 つの象限ベジェと直線でパスを作って HFD/GIQ/走査線で描く。null.dc=FALSE、角 0x0 は TRUE (直矩形になる)。

## SetDIBitsToDevice の色の変換と、画素の無い CreateDIBSection (dibdevice.golden、2026-12-21、日本語版 Windows 808)

- 24 ビットと 8 ビットの DIB を 32 ビットの DIB セクションへ写せる。biClrUsed が 10 の 8 ビットの DIB の、10 以上の番号の画素は黒。
- 高さが負の DIB を全部の走査線で渡すと、像は上下が逆になる。
- CreateDIBSection は、幅が 0 以下か高さが 0 なら NULL を返し、ppvBits へ NULL を書き、最後のエラーは変えない。
- SelectObject(DC, NULL) は NULL を返し、何も選ばず、最後のエラーを変えない。

## W 版の書体と文字の関数 (guest/widefont.ja-golden、808、2026-12-21、体験版 47d8)

高さ 64・幅 32・太さ 100・文字集合 DEFAULT_CHARSET・出力の精度 4・品質 PROOF の「ＭＳ ゴシック」を、色の表が白から黒へ並ぶ 8 ビットの DIB に選んで測った。

- EnumFontFamiliesExW: 文字集合 0x80・0x88・0x86・0 は呼び戻しが一回ずつ。OS/2 に無い 0x86・0x88 も頼んだ文字集合のまま来て、文字集合の名前が CHINESE_GB2312・CHINESE_BIG5 になる。DEFAULT_CHARSET は 0x80・0・0xA1・0xA2・0xBA・0xEE・0xCC の七回。空の名前の答えは測っていない。無い名前は呼ばずに 1。最後のエラーは変えない。
- GetOutlineTextMetricsW: 構造は 216 バイトで、名前 (ファミリ・全体の名前・形・識別の名前の日本語) が 0xD8 から続く。どの寸法も em の単位の値を拡大した近い整数 (半分は 0 から遠い方)。大文字の高さは em の 1/2、小文字の高さは em の 1/4。212 バイトの出力先には前の 212 バイトを書いて 212 を返し、頭の大きさの語は全体の大きさのまま。最後のエラーは変えない。
- TextOutW: ClearType を使う設定でも、8 ビットの DIB の画素は文字の色と背景の色の二つだけ。輪郭はフォントの命令 (fpgm・prep・字形の命令) で升目へ合わせてから、画素の真ん中で灯す。背景は送り幅と高さの矩形ちょうどで、最後のエラーは 0。
- GetCharABCWidthsFloatW: 値は全て整数。字の左端は命令で合わせた輪郭の左端から 1/2 画素を引いて切り上げ、右端は 1/2 画素を足して切り捨て (半分は輪郭の外の側)。灯した画素の端とも、合わせる前の輪郭の端とも一致しない文字がある。最後のエラーは変えない。
- GetTextExtentPoint32W: 半角は 32、全角は 64、高さは 64。最後のエラーは 0。
- 921 文字 (ASCII、半角の片仮名、JIS の記号・仮名・ギリシャ・キリル・罫線、第一・第二水準から等間隔の漢字) の画素の要約と幅が全て sake と一致する。

## ダイアログの書体の名前 (guest/fontsubst.golden・textsys.golden・textstrike.golden、808、2026-12-21、体験版 4907)

- MS Shell Dlg 2 は Tahoma に置き換わる (8 ポイントは高さ 13・上 11、ダイアログの基準の単位 6x13)。機械に無い書体は、文字集合 0 なら
  Arial になる。Tahoma に無い文字の繋ぎの先の最初は MS UI Gothic
- 無い書体を名指すダイアログは System の書体で作る (ダイアログの基準の単位は 8x18)

## テキスト計測 (gditext.golden で確定)

- 既定フォント (SYSTEM_FONT) の計測: 高さ 18・上がり 16・下がり 2・内行間 0・外行間 2・平均幅 8・最大幅 16・太さ 400。TEXTMETRICA は実機では 53 バイトだけ書く (56 バイト構造体の末尾 padding は残る)。残りの LONG は overhang 0・digitized aspect 96/96、BYTE は first 0x20・last 0xff・default 0x80・break 0x20・italic/underline/strike 0・pitch 1・charset 0x80
- GetTextExtentPoint32A: 幅は ASCII 95 文字の実測表 (crates/sake/src/win/gdi32/text/metrics.rs WIDTHS) の和、高さは空でなければ 18。ASCII 外と既定外フォントは unsupported — 日本語ゲームの文字列はここで止まるので、cp932 の幅の測定が次の課題
- GetTextExtentExPointA: fit/lpDx は ANSI 版ではバイト単位。cp932 の 2 バイト文字は両バイトに同じ累積幅。fit NULL なら maxwidth を無視する。lead byte に続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ済み)
- 実機では NULL の文字列を渡すとクラッシュする (プローブから外した)
- SetTextAlign は値を確かめず覚えて前の値を返す。GetCurrentObject は選べない種類 (領域 8 など) に 0 を返す (unsupported ではない)
- SetPaletteEntries はパレットの終わりまでに収まった数を返す

## ファイルのフォント AddFontResourceExA・RemoveFontResourceExA (fontfile.golden、英語版 Windows、2026-12-20)

- 無いファイルの名前 ("Inconsolata_gt.ttf"、Liar-soft のゲームが起動で呼ぶ) は、旗 FR_PRIVATE (0x10) でも 0 でも登録が 0 で最後のエラーは ERROR_FILE_NOT_FOUND (2)。外すのも 0 と 2。sake は実装済み (gdi32/text/fontfile.rs)。
- あるファイル (guest/gdifont.c の小さい TrueType をファイルに書いたもの、cp932 のカバレッジあり) を FR_PRIVATE で登録すると 2 を返し、最後のエラーは SetLastError(1234) の後でも 2 になる。二度目も 2。外すと 1・1 (登録の数だけ)、三度目は 0。最後のエラーは外す各呼び出しの前に設定しなかったので、外すときに変えるかは分からない。sake はファイルの中身を関数の中で読めないので、あるファイルは `FileFontRegistration` で止める (この測定は golden から外した)。

## ファイルのフォントの登録と GetTextMetricsW (guest/fontfilew.ja-golden、808 の日本語版 Windows、2026-12-21)

- AddFontResourceExW(L"kzfont.ttf", FR_PRIVATE, NULL) (今のディレクトリのファイル、OS/2 に cp932 のカバレッジ) は 2 を返し、成功しても最後のエラーを ERROR_FILE_NOT_FOUND にする。登録したフォントは族の名前で選べる (GetTextFaceA は族の名前)。
- RemoveFontResourceExW は登録の数だけ TRUE、残りが無ければ 0。どちらも最後のエラーは ERROR_FILE_NOT_FOUND。
- GetTextMetricsW は padding まで 60 バイトを書く。LONG は GetTextMetricsA と同じ規則。登録したフォントで太さ 0 を頼むと usWeightClass (400)。
- 文字: ＭＳ ゴシック (OS/2 の最初 0・最後 0xFFEE) は 0・0xFFEE・0xFF65・2、kz (0x20・0xFF6B) は 0x20・0xFF6B・0xFF65・0x20 (どちらも SHIFTJIS_CHARSET を頼んだとき)。
- 形: ＭＳ ゴシック 0x36、kz (PANOSE 2・0、post の等幅) 0x06。
- GetGlyphOutlineW (GGO_METRICS・GGO_BITMAP・GGO_GRAY8_BITMAP) も同じ実行で測った (sake では未だ比べていない)。19 画素の ＭＳ ゴシック の GGO_BITMAP は埋め込みのビットマップの形 (A は黒箱 7×14) で、GGO_GRAY8_BITMAP は輪郭 (10×15) から。生の出力は project files の sake-gold/fontfilew-808.txt (SHA-256 3adcdb2d…)。

## メモリフォント/TextOut の確定済みの規則

- TextOutA/ExtTextOutA のメモリフォント描画、高さ 0 の既定の大きさ、cmap の形式 12 の抜け、合成斜体のドロップアウト、GetGlyphOutlineA (GGO_BITMAP) は実装済みで三者一致。
- 高さ 0 は em の高さ 18。どの upm でも ppem は 18 で、tmHeight は上がりと下がりをそれぞれ丸めて足す (セルを丸めるのではない)。
- GetGlyphOutlineA: MAT2 が NULL だと実機は GDI_ERROR。FIXED (16.16) の単位行列 {0x10000, 0, 0, 0x10000} が要る。黒い箱は上がりと下がりの範囲の行、ビットマップは上から下で行は DWORD 揃え、原点は (x0, 範囲の最後の行+1)。
- 罠: apis.toml の挿入は最初の `[[api]]` の前に書くと散文ヘッダを壊す — エントリは名前順で最初の実エントリの前に。
- 罠: LOGFONT の負の高さは u32 のビット列 — `i32::from_le_bytes(v.to_le_bytes())` でビットキャストする (try_from は失敗する)。
- 罠: sake-testkit のビルドのハッシュのディレクトリはソースが変わると変わる。決め打ちのパスで exe を写すと古いバイナリで測定してしまう。mtime で最新を選ぶこと。
- memfont の文字は ASCII (0x20-0x7E) と SHIFTJIS_CHARSET の cp932 に対応。cp932 は cmap の advance を使い、不正な単位は置き換え文字の幅、GetCharWidth32A の 16 bit 番号は lead byte が上位バイト。ExtentEx の累積幅はバイト番号で 2 バイト文字の両方に同じ幅が入る。cp932 のカバレッジを持つフォントの AddFontMemResourceEx の数は 2。
- 不正な cp932 単位は Windows の cp932 変換で U+30FB になり、TextExtent 幅は glyph 0 ではなく font linking 側の hinted な幅。正負の高さ 1..256 と太さ 400/700 を実機で測り、crates/sake/src/win/gdi32/text/metrics.rs の表にした。太字は常に +1、高さ 0 は -18 と同じ。257 以上は未測定で 256 の幅の比による近似。生の実測は target/memfont-link-sweep-256.txt / target/memfont-link-sweep-neg256.txt。

## 上の 8 ビットに印のある COLORREF (guest/palrgb.golden、808、2026-12-21、体験版 b502)

- PALETTERGB (0x02) は下の 24 ビットの色。PALETTEINDEX (0x01) は標準のパレットの項目の色で、項目の外なら黒。DIBINDEX (0x10FF) は描く先の色表の色で、色表の無い形式なら黒。
- GetObjectA と SetTextColor・SetBkColor の返す前の値は、印を付けて渡した値のまま。SetPixel の返す値と画素は求めた色。

## 中空のブラシで塗る (guest/hollowfill.golden、808、2026-12-21、体験版 9ecf)

- BitBlt の転送元の DIB の外に当たる転送先の画素は、ROP (SRCCOPY・SRCINVERT)・DIB の向きによらず変わらない。全部が外でも TRUE で、最後のエラーは変えない (bltedge.golden)。
- FillRect は 1、PatBlt と BitBlt は、パターンを使う ROP なら何も描かずに TRUE。最後のエラーは変えない。パターンを使わない ROP は普段どおり描く。
- 三項の ROP の 256 の番号の全てを BitBlt で、転送元を使わない番号を PatBlt で確かめた。

## 互換ビットマップの GetDIBits と GetDIBColorTable (guest/compatbits.golden、CI の Windows と 808、2026-12-21、体験版 9ecf)

- 画面と互換のビットマップを 32 ビットで読むと、WHITENESS で塗った画素は 0xFFFFFFFF、BLACKNESS と作ったままの画素は 0。24・16 ビットと行の向き・走査線の番号の規則は、同じ形の DIB セクションと同じ。
- GetDIBColorTable は装置のビットマップと 16・24・32 ビットの DIB で 0 と ERROR_INVALID_HANDLE、数 0 は 0 で最後のエラーを変えない。既定のビットマップは黒と白の 2 色。

## 写像の形・中間調のパレット・DIB_PAL_COLORS の DIB セクション (guest/mapmode.golden・halftone.golden・dibpal.golden、808、2026-12-20)

- SetGraphicsMode(GM_COMPATIBLE) は前の形 1 を返し、最後のエラーを変えない。0・3・0xFFFFFFFF は 0 と ERROR_INVALID_PARAMETER (87) で形を変えない。NULL の DC は SetGraphicsMode が 0 と 87、GetGraphicsMode が 0 で最後のエラーを変えない。画面の DC とメモリの DC で同じ (gfxmode.golden)。
- SetMapMode(MM_TEXT) は前の形 1 を返す。形 0 と 9 は 0 で、形も最後のエラーも変えない (画面の DC と互換のメモリの DC で同じ)。NULL の DC は SetMapMode・GetMapMode とも 0 と ERROR_INVALID_PARAMETER (87。他の属性の関数の 6 と違う)。形 2 から 8 は測っていない。
- CreateHalftonePalette は画面の DC と NULL で同じ 256 項目 (GetObjectA は 2 を返して数 0x100)。0 から 9 と 246 から 255 は旗 0 の既定の 20 色、他は旗 PC_NOCOLLAPSE (4)。最後のエラーは変えない。
- CreateDIBSection の DIB_PAL_COLORS は 16・24・32 ビット (色表は無い) なら DIB_RGB_COLORS と同じに作る。使い方 2 は *ppvBits へ NULL を書き、ERROR_INVALID_PARAMETER で NULL。
- GetObjectA(DIB, 84): DIBSECTION を書いて 84。BITMAPINFOHEADER は大きさ 40・幅・正の高さ・planes 1・ビット数・圧縮・行の幅と高さの積・色の数 0。作るときの解像度 (0x111・0x222) と重要な色の数 (0x33) は写さず 0。16 ビットは BI_RGB で作っても BI_BITFIELDS (3) と 5-5-5 のマスク。dshSection は NULL、dsOffset は 0。

## 大きい「ＭＳ ゴシック」と「メイリオ」 (guest/bigfont.ja-golden・meiryow.ja-golden、808、2026-12-22、体験版 47d8)

- 「メイリオ」の EnumFontFamiliesExW は「ＭＳ ゴシック」と同じ文字集合の並びで呼び戻す (0x80・0x88・0x86・0 は一回ずつ、DEFAULT_CHARSET は七回)。
- OS/2 の usLastCharIndex が 0xFFFF の「メイリオ」の tmLastChar は、文字の対応 (cmap) にある BMP の最後の文字 (0xFFEE)。0xFFFF のままにはならない。
- 高さ 120 と 140 の「ＭＳ ゴシック」も、8 ビットの DIB では命令で升目へ合わせた輪郭を平滑化せずに描く。半角の文字列の GetTextExtentPoint32W の後の最後のエラーは走るたびに 0 か元の値のどちらかになるので、golden に入れない。
- 808 の meiryo.ttc は 6.52 で、scripts/ci/fonts.sh の取り寄せる 6.51 と、寸法・輪郭・命令の表は同じ (違うのは head・name・cmap・DSIG)。

## 大きさと幅を変えた字の形 (guest/glyphsizes.golden・glyphlarge.golden・glyphwidths.golden・glyphwhole.golden・glyphdense.golden・guest/glyphbold.ja-golden、808、2026-12-21、体験版 e155)

- em の単位の座標は、大きさを掛けて 1/64 画素にするとき、半端を上へ丸める (負の座標も。0 から遠い方へ丸める FreeType と違う)。
- lfWidth が正なら、横の em の画素の数は幅 × em の単位 / 平均の幅 (MS Gothic は幅の 2 倍)、0 なら縦と同じ。縦横が違うとき、CVT は大きい方の大きさで持ち、小さい方の軸では比 (16.16) を掛けて読む。その積の半端は 0 から遠い方へ丸める (CVT は負の値もあり、比がちょうど 1/2 の大きさで分かる)。
- SCANTYPE は 17 画素までが 0 (先端も補う)、18 から 64 画素が 1、64 画素を超えると補わない。256 画素以上はグリフの命令を実行しない (どれもフォントの prep の決まり)。
- 輪郭が裏返しに重なって、行の灯り終えが灯り始めより左に来る組も、二つの間の標本を灯す (高さ 29 の U+7589、8 の U+6B59、17 × 幅 7 の太字の U+8A6E)。
- 黒い箱を切る下の行は、面の下の行の単位の数に大きさを掛けて半分を上へ丸めた数。tmDescent と同じ (高さ 32 では 4.5 が 5。U+0429・U+254B)。
- 等幅の面の全角の字の送り幅は、半角の幅を丸めてから 2 倍したもの (17 画素で 18、太字は 19)。どの字を全角とみなすかは既定の ANSI コードページで違う: 932 (808) は CP932 の 2 バイトの字の全て、1252 (CI の Windows、guest/glyphadvance.golden) はそのうち U+0451 まで・U+2160 から U+2312・U+2500 から U+254B・U+3000 を除いたもので、除いた字は em の単位の幅をそのまま丸めた 17 画素。字の形と黒い箱は同じ。
- U+FF65 (半角の中点) だけは、面のファイルのグリフ (四角) でなく丸い点が返る。808 (932) では MS Gothic・MS PGothic・MS UI Gothic のどれでも、CI の Windows (1252) では MS PGothic は自分の四角 (guest/glyphhash.golden)。Windows が別のフォントの字を使うので、sake は形を答えずに止める。
- 太さ 700 と 900 は同じ形で、GetTextMetricsA の太さはどちらも 700。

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

## 日本語版の MS Shell Dlg 2 (guest/shelldlg.ja-golden、808、2026-12-22、体験版 4907)

- 行の寸法は Tahoma: 上は 2049/2048、下は 423/2048 の em の倍 (四捨五入)。英字 (0x20 から 0x7E) の幅も Tahoma で、英語版 Windows の
  Tahoma と同じ。0x5C だけは円記号で、つないだ MS UI Gothic の幅になる。
- 日本語の字は同じ em の画素の数の MS UI Gothic の画素で、基線を揃えて描く。11 画素だけは 12 画素、13 画素だけは 15 画素の字になる。
  太さ 700 は太さ 400 より 1 画素ずつ広い。
- 正の lfHeight (行の高さ) では em が画素の整数にならず、上と下が負の lfHeight の寸法と違うことがある (26 は上 22・内側の余白 5)。
- DS_SHELLFONT のダイアログの基準の単位は 7 ポイントから順に 5x11・6x13・7x14・7x16、12 ポイントは 9x19。体験版 4907 の起動メニュー
  (275x108) のクライアントは 413x176。

## 楕円・弧と kikizake の lines の一致

Ellipse は枠とペンつきの塗りがパスの 4 つのベジェ + HFD + GIQ で幅・高さ 1..40 の実機掃引と一致し、PS_NULL の塗りも同じ範囲の実測表で一致する。kikizake lines の細いペンでは line/ROP2/style/rectangle/ellipse/roundrect/arc/pie/chord/arcto/polygon/fillrect/framerect/invertrect の各系列が全件一致する (roundrect/arc 系は win32k の float32 の角度とベジェ + HFD + GIQ の移植)。random 系列を含む lines.txt 673 ケースは全件一致する (太いペンと PS_INSIDEFRAME も実装済み)。6.5 画素以上の幾何ペンは実機と照らしていない。
Arc/Chord/Pie/ArcTo は guest/gdiarc.golden の実機測定と三者一致する。径の角度は win32k の float32 の arctan 表、弧は円の象限ベジェを 28.4 固定小数点へ写して HFD で平坦化し、枠は GIQ、中は 28.4 の走査線。ArcDirection の反転と ArcTo の接続線・最終位置も実機掃引と一致する。

## 楕円領域 (CreateEllipticRgn)

幅と高さが 1 から 40 の行ごとの区間は、このマシンの実機掃引 (`target/kz/ellsweep40-real.txt` から生成) を
`crates/sake/src/win/gdi32/regions/elliptic40.hex` の packed hex 表に写して実装済み。1 から 16 は kikizake の実機オラクルとも一致する。
`guest/gdiellrgn.golden` の代表的な大きさと三者一致する。41 以上の幅と高さは実機未測定で、整数の楕円式による近似。
Windows は Wine の Zingl アルゴリズムとは違う走査をするので、大きいサイズを確かめるときは実機プローブを増やすこと。
Ellipse の枠とペンつきの塗りは表ではなく、パスの Ellipse の 4 つのベジェを HFD で平坦化して GIQ の線でなぞる規則。
ペンつきの塗りは先に平坦化した形を 28.4 の走査線で塗ってから輪郭を引く。この規則は幅・高さ 1..40 の全掃引で実機と一致した。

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

## 機械のフォントの埋め込みビットマップの字 (guest/strikes.golden、CI の Windows、2026-12-21、体験版 2037)

- msgothic.ttc の三つの面 (MS Gothic・MS UI Gothic・MS PGothic) は、縦横 7 から 22 画素の同じ埋め込みビットマップ (EBLC・EBDT) を分け合う。その大きさの SHIFTJIS_CHARSET のフォントの TextOutA は、像の点を文字の色でそのまま置く (濃淡は付かない)。
- 品質 (guest/textstrike.golden の quality、808、2026-12-22、MS UI Gothic・MS Gothic の 10 から 22 画素、体験版 2037 の設定の窓): 0 から 3・5・6 は全て同じビットマップの点。ANTIALIASED (4) は 20 画素まで同じで、21 と 22 画素では違う画素になる (面の gasp が灰色 GASP_DOGRAY を許すのは 21 画素から)。
- 送り幅 (guest/kanawidth.ja-golden、808、2026-12-22、三つの面の 8 から 32 画素の記号・かな・ギリシャ文字・キリル文字・漢字):
  - 等幅の面 (MS Gothic) の奇数の大きさでは、全角の送り幅が半角の幅の画素の数の 2 倍 (11 画素で 12。ビットマップの無い 23 画素からも、太字も同じ。guest/textstrike.golden の text と doubles)。他は hmtx を大きさに合わせて丸めた値。
  - 可変の幅の面は、LTSH の yPels から上の大きさでは hmtx を大きさに合わせて丸めた値 (MS UI Gothic は全ての字の yPels が 1 なので、全ての大きさ)。
  - yPels より小さい大きさ (MS PGothic のかなの一部) は、ビットマップの像の送り幅 (horiAdvance)。像の無い 23 画素からは、字の命令を実行した送り幅。
- 行の上端から基準の線までは usWinAscent を大きさに合わせて丸めた値 (tmAscent)。tmHeight の外に出る行は切れる。
- CP932 に文字の無い組は U+30FB (・) を描く。不透明 (OPAQUE) なら先に行の範囲を背景の色で塗る。最後のエラーは変えない。

## 機械のフォントの送り幅の決まり方 (guest/widedbcs.golden、808、2026-12-22、体験版 b502)

- msgothic.ttc の LTSH の値がその大きさより大きいグリフは、埋め込みビットマップか、ヒントの付いた輪郭の送り幅。他は hmtx を線形に縮めた幅。
- MS Gothic の全角は、奇数の大きさでは半角の幅の 2 倍 (0x815B から 0x88FC までが大きさより 1 広い)。
- 線形の幅は 1/64 画素で半分を切り上げてから、画素で半分を切り上げる (端数が 126/256 と 127/256 の幅も切り上がる)。

## 消したオブジェクトの GetObjectA (gdigone.golden)

- 消したビットマップとパレットは最後のエラーを変えずに 0、ブラシは ERROR_INVALID_PARAMETER で 0。どれも何も書かず、出力先が NULL なら
  生きているときと同じ大きさ (24・2・12) を返す
- 消した領域と DC は、出力先によらず ERROR_INVALID_HANDLE で 0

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

## 資源のビットマップ LoadBitmapA (loadbitmap.golden、英語版 Windows)

- 中身の詰めた DIB を画面と同じ 32 ビットの装置のビットマップにする。上から下の DIB は NULL (最後のエラーは変えない)
- 色表は biClrUsed (0 なら 2^ビット数) の項目 (CORE は 2^ビット数)。画素は色表の後から読み、資源の外のメモリも読む
- 5・6 ビットのチャンネルは上のビットを繰り返し、10 ビットの BI_BITFIELDS は上の 8 ビット
- 32 ビットの BI_RGB の上の 8 ビットは装置のビットマップに残り GetBitmapBits で読める
- RLE は biSizeImage バイトの符号を読み、書かれない画素は黒
