# GDI の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## 24 ビットの StretchDIBits と GetWindowOrgEx (guest/wizart.golden、808、2026-12-22、体験版 c02c)

- 24 ビットと 8 ビットの DIB も、伸縮の写像と走査線の数え方は 32 ビットと同じ。高さが負の DIB は上の行から並ぶ。
- GetWindowOrgEx は DC でないハンドル・NULL の POINT で FALSE。成功も失敗も最後のエラーを変えない。SaveDC と RestoreDC は原点を戻す。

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

## DC の属性と標準の DC_BRUSH・DC_PEN (guest/dcattr.golden、CI の Windows、2026-12-22)

- DC_BRUSH (18) と DC_PEN (19) の色はオブジェクトでなく DC にあり、SaveDC と RestoreDC で戻る。初めは白と黒。色はどの値でも確かめずに覚え、描くときに直の色・PALETTEINDEX・DIBINDEX を読み分ける (ビット 24 が立てば PALETTEINDEX、0x10FF0000 のビットが全て立てば DIBINDEX で黒)。
- SetICMMode の ON は、DC ごとに初めての時だけ最後のエラーを変える。DIB セクションを選んだ DC は 0 で OFF になり、その後で他のビットマップを選んで ON にすると、また初めてとして最後のエラーを変える (managed.device)。別の DC では、DIB セクションでの失敗を挟まなければエラーを変えない (order.*)。既に ON の DC は DIB セクションを選んでいても TRUE。
- GdiSetBatchLimit は 0 で 20 に戻し、20 を超える数は変えずに 0。
- CreateDC と CreateIC は、ドライバーの名前が DISPLAY なら装置の名前を見ない。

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

## GetFontLanguageInfo (guest/fontlang.golden、CI の Windows、2026-12-22)

- DC でないハンドルは 0x8000、ビットマップのフォントは 0、輪郭のフォントは 0x40000。面の大きさ・太さ・文字集合・品質では変わらない。
- 詰め幅の表 (kern) の、形 0 の最初の副表に組があれば 8 を足す。縦・最小・交差の印は見ない。形 0 の最初の副表が空なら、次の副表に組があっても足さない。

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

## 灰色の滑らかさの字とグリフの番号 (guest/glyphindex.golden、crates/sake-gdi32/src/text/font/held/glyphs/measured.txt、CI の Windows、2026-12-27)

- ANTIALIASED_QUALITY の字の命令は白黒の版のまま、GETINFO の灰色のビット (12) が立ち、射影は成分ごとに丸め、単位ベクトルは最も近いもの、斜めの射影の点の動きは ClearType と同じ。SCANTYPE 4 と 5 は smart な補い (5 は先端を除く)。
- ExtTextOutW (白を黒に) の濃さは横と縦 4 の標本の数 0 から 16 で 0, 0, 104, 124, 140, 154, 167, 178, 189, 199, 208, 217, 225, 233, 240, 248, 255。GetGlyphOutlineW(GGO_METRICS) の黒い箱はこの 4 の標本の箱。
- MS Gothic の埋め込みのビットマップの大きさは字の升の像で、GGO_METRICS の黒い箱は灯る点だけ。
- gasp が灰色にしない大きさの Microsoft Sans Serif 13 画素は GGO_GRAY8 が 2 字で 1 標本違ったので、埋め込みのビットマップも無い大きさは断る。

## 正の lfHeight の字の大きさ (guest/fontcell.golden、CI の Windows、2026-12-27)

- VDMX のある面 (Microsoft Sans Serif・Verdana・Segoe UI) の正の高さは、VDMX の行の高さ (yMax - yMin) がその高さの大きさがあれば一番小さいもの、無ければその高さに一番近い低い行の高さを持つ一番大きいもの。8 から 120 で寸法が一致 (12 から 120 は GetTextMetricsW の全部)。
- Segoe UI の TEXTMETRICW の (最初, 最後, 既定, 区切り) は (13, 0xFFFD, 12, 13)。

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

## W の家族の列挙と CreateFontIndirectExW (guest/fontfamw.golden・fontexw.golden、CI の Windows の 1252 の設定、2026-12-22)

- EnumFontFamiliesW と EnumFontsW は、名前 (空でも) があれば同じ書体を同じ順に渡す。NULL なら、EnumFontsW だけが可変の書体 (Cascadia Code・Cascadia Mono) の形ごとの 4 行も渡す。
- 1 つ目の引数は 284 バイト (ENUMLOGFONTW)。2 つ目は TrueType なら NEWTEXTMETRICW、他は TEXTMETRICW。
- DC でないハンドルは ERROR_INVALID_HANDLE で 0。他は最後のエラーを変えない。
- CreateFontIndirectExW は LOGFONTW の部分だけがフォントを決める。軸の数が 16 を超えれば最後のエラーを変えずに NULL。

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
- 日本語版 (932、guest/dlgpitch.ja-golden、808、2026-12-22、体験版 2061): 論理フォントの lfPitchAndFamily は、DIALOGEX で面の名前を
  書けば等幅 0x31・可変 0x32、古い DIALOG は 0。DS_SHELLFONT は関わらない。名前は書いた綴り (英語か日本語) のまま
- 無い書体を名指すダイアログは System の書体で作る (ダイアログの基準の単位は 8x18)

## テキスト計測 (gditext.golden で確定)

- 既定フォント (SYSTEM_FONT) の計測: 高さ 18・上がり 16・下がり 2・内行間 0・外行間 2・平均幅 8・最大幅 16・太さ 400。TEXTMETRICA は実機では 53 バイトだけ書く (56 バイト構造体の末尾 padding は残る)。残りの LONG は overhang 0・digitized aspect 96/96、BYTE は first 0x20・last 0xff・default 0x80・break 0x20・italic/underline/strike 0・pitch 1・charset 0x80
- GetTextExtentPoint32A: 幅は ASCII 95 文字の実測表 (crates/sake-gdi32/src/text/metrics.rs WIDTHS) の和、高さは空でなければ 18。ASCII 外と既定外フォントは unsupported — 日本語ゲームの文字列はここで止まるので、cp932 の幅の測定が次の課題
- GetTextExtentExPointA: fit/lpDx は ANSI 版ではバイト単位。cp932 の 2 バイト文字は両バイトに同じ累積幅。fit NULL なら maxwidth を無視する。lead byte に続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ済み)
- 実機では NULL の文字列を渡すとクラッシュする (プローブから外した)
- SetTextAlign は値を確かめず覚えて前の値を返す。GetCurrentObject は選べない種類 (領域 8 など) に 0 を返す (unsupported ではない)
- SetPaletteEntries はパレットの終わりまでに収まった数を返す

## パレットのない画面のパレットの関数 (guest/palsys.golden、CI の Windows、2026-12-22)

- GetSystemPaletteEntries は 0 を返しながら 256 個の項目 (前後の 10 個ずつが標準の色、間は 0) を書く。GetSystemPaletteUse と SetSystemPaletteUse は常に 0。
- 最も近い項目は赤・緑・青の差の二乗の和が最も小さい項目で、同じなら前の番号。

## ビットマップの模様のブラシの並び (guest/bmpmake.golden・patphase.golden・patmix.golden・patshape.golden、CI の Windows、2026-12-22)

- 模様はビットマップの大きさのまま並ぶ (8x8 に切らない)。白黒の模様は塗るときの DC の文字の色と背景の色。
- 縦の位置は原点からの差を高さで割った 0 以上の余り。
- 横の位置は、切り抜いた後の矩形ごとに左の端で一度だけ決まり、そこから順に並ぶ。模様を写す・反転して写す・XOR する混ぜ方 (ROP3 の 0xF0・0x0F・0x5A、ROP2 の 13・4・7) で幅が 4 以上なら、原点からの差を幅で割った 0 以上の余り。
- 幅 3 以下の模様と、他の混ぜ方の全ての幅では、差のバイト数を符号なしの 32 ビットと読んで模様の行のバイト数で割った余り。原点より左から塗ると、2^32 が行のバイト数で割り切れない分だけずれる。24 ビットの面では画素の境に揃わず、色のバイトが混ざる。

## ビットマップを作る関数 (guest/bmpmake.golden・dibmono.golden、CI の Windows、2026-12-22)

- 幅か高さが 0 なら、どの関数も標準の 1x1 のビットマップ (GetStockObject(21)) を返す。それを選んだ DC からの BitBlt は、何も描かずに TRUE。
- CreateDIBitmap の CBM_INIT で白黒にするとき、色表の DIB は最も白に近い番号 (同じなら前) だけが白、直の色の DIB は使わないビットが全て 0 の純白だけが白。
- BitBlt の転送元がビットマップの外にはみ出る部分は描かない。

### 英語版の MS Shell Dlg (Microsoft Sans Serif) の字の画素 (guest/shellglyphs.golden・shellglyphslarge.golden・shellglyphlines.golden、CI の Windows)

- 高さ -11・-12・-13・-14・-15・-16・-18・-19、品質 0・1・2・5 の 1252 の字は (太字は下の合わない字を除く)、グリフの命令を ClearType の描き方で実行して描く (crates/sake-font/src/bytecode/subpixel.rs)。画素は実機と一致する。
- 白黒の実行との違い: GETINFO の版は 40 で、ClearType (ビット 13) と白黒の幅への合わせ (ビット 14) を答える。射影は成分ごとに丸め、向きは最も近い 2.14 の値にする。横へ射影する丸めは 1/16 画素で、CVT に寄せる幅は 1/16、最小の距離は半分。字の間隔を整える関数を持つ面は記憶域の 24 番が 0 と読める。大きさごとに点をずらす関数の SHPIX と DELTAP は、縦に触った点の縦の動きだけ。IUP[x] の前に、点の置かれた関わりをたどって白黒の送り幅に合わせて横へ寄せる。SCANTYPE 4 の細い所は、二つの交わりの真ん中に近い方の標本を灯す。
- 0x80 以上の字のうち画素が合わないのは、¥ (どの大きさも)、ƒ (-12・-18・-19)、ˆ と ™ (-19)、¾ と ç (-16)、Ø (-12・-13)、ø (-15)。送り幅はどの字も合う。面に字の無いバイト (0x81・0x8D・0x8F・0x90・0x9D) の Windows の結果は測っていない (guest/shellwest.golden・shellmidwest.golden など)。
- 太字 (guest/shellbold*.golden) は、命令の実行の送り幅を 1 画素、大きさを掛けただけの送り幅を em の 2048 単位の 40 だけ広げて実行し、像を 1 画素右へ重ねる。送り幅は全部の字で合う。画素が合わないのは、太字でない字の合わないものに加えて、11 の '7'・ƒ・ç、12 の '7'・'K'・'X'・'Y'、13 の '7'、14 の 'K'・'X'・Ÿ・Ý、15 の '*' で、これらは TextOut が断る。
- 高さ -17・-20・-21・-22・-24・-27 は ASCII の字の画素が合わず (送り幅は合う)。-8 から -10 を直接頼むと白黒の実行が字の送り幅を出せない。
- この書体の他の大きさ・他の字と、グリフの番号で描く他の字は、測っていないので TextOut が断る。"MS Shell Dlg" の高さ -9 から -12 は -11、-13 から -15 は -13 の寸法と画素になる ("Microsoft Sans Serif" を直接頼むと頼んだ大きさのまま、guest/shellsnap.golden)。
- Microsoft Sans Serif の TEXTMETRICA の最初・最後・既定・区切りの文字は 0x1E・0xFF・0x1F・0x20 (usFirstCharIndex が 0x20、guest/shellsnap.golden)。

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
- 罠: LOGFONT の負の高さは u32 のビット列 — `i32::from_le_bytes(v.to_le_bytes())` でビットキャストする (try_from は失敗する)。
- 罠: sake-testkit のビルドのハッシュのディレクトリはソースが変わると変わる。決め打ちのパスで exe を写すと古いバイナリで測定してしまう。mtime で最新を選ぶこと。
- memfont の文字は ASCII (0x20-0x7E) と SHIFTJIS_CHARSET の cp932 に対応。cp932 は cmap の advance を使い、不正な単位は置き換え文字の幅、GetCharWidth32A の 16 bit 番号は lead byte が上位バイト。ExtentEx の累積幅はバイト番号で 2 バイト文字の両方に同じ幅が入る。cp932 のカバレッジを持つフォントの AddFontMemResourceEx の数は 2。
- 不正な cp932 単位は Windows の cp932 変換で U+30FB になり、TextExtent 幅は glyph 0 ではなく font linking 側の hinted な幅。正負の高さ 1..256 と太さ 400/700 を実機で測り、crates/sake-gdi32/src/text/metrics.rs の表にした。太字は常に +1、高さ 0 は -18 と同じ。257 以上は未測定で 256 の幅の比による近似。生の実測は target/memfont-link-sweep-256.txt / target/memfont-link-sweep-neg256.txt。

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

## 埋め込みビットマップの太字と GetClipBox (guest/wizpaint.ja-golden、808、2026-12-22)

- 太字は、埋め込みビットマップの点を 1 画素右にもう一度打つ。
- GetClipBox の矩形は、SetViewportOrgEx と SetWindowOrgEx で動かした論理の座標。

## 大きい「ＭＳ ゴシック」と「メイリオ」 (guest/bigfont.ja-golden・meiryow.ja-golden、808、2026-12-22、体験版 47d8)

- 「メイリオ」の EnumFontFamiliesExW は「ＭＳ ゴシック」と同じ文字集合の並びで呼び戻す (0x80・0x88・0x86・0 は一回ずつ、DEFAULT_CHARSET は七回)。
- OS/2 の usLastCharIndex が 0xFFFF の「メイリオ」の tmLastChar は、文字の対応 (cmap) にある BMP の最後の文字 (0xFFEE)。0xFFFF のままにはならない。
- 高さ 120 と 140 の「ＭＳ ゴシック」も、8 ビットの DIB では命令で升目へ合わせた輪郭を平滑化せずに描く。半角の文字列の GetTextExtentPoint32W の後の最後のエラーは走るたびに 0 か元の値のどちらかになるので、golden に入れない。
- 808 の meiryo.ttc は 6.52 で、`sake-ci fonts` の取り寄せる 6.51 と、寸法・輪郭・命令の表は同じ (違うのは head・name・cmap・DSIG)。

## 大きさと幅を変えた字の形 (guest/glyphsizes.golden・glyphlarge.golden・glyphwidths.golden・glyphwhole.golden・glyphdense.golden・guest/glyphbold.ja-golden、808、2026-12-21、体験版 e155)

- em の単位の座標は、大きさを掛けて 1/64 画素にするとき、半端を上へ丸める (負の座標も。0 から遠い方へ丸める FreeType と違う)。
- lfWidth が正なら、横の em の画素の数は幅 × em の単位 / 平均の幅 (MS Gothic は幅の 2 倍)、0 なら縦と同じ。縦横が違うとき、CVT は大きい方の大きさで持ち、小さい方の軸では比 (16.16) を掛けて読む。その積の半端は 0 から遠い方へ丸める (CVT は負の値もあり、比がちょうど 1/2 の大きさで分かる)。
- SCANTYPE は 17 画素までが 0 (先端も補う)、18 から 64 画素が 1、64 画素を超えると補わない。256 画素以上はグリフの命令を実行しない (どれもフォントの prep の決まり)。
- 輪郭が裏返しに重なって、行の灯り終えが灯り始めより左に来る組も、二つの間の標本を灯す (高さ 29 の U+7589、8 の U+6B59、17 × 幅 7 の太字の U+8A6E)。
- 黒い箱を切る下の行は、面の下の行の単位の数に大きさを掛けて半分を上へ丸めた数。tmDescent と同じ (高さ 32 では 4.5 が 5。U+0429・U+254B)。
- 等幅の面の全角の字の送り幅は、半角の幅を丸めてから 2 倍したもの (17 画素で 18、太字は 19)。どの字を全角とみなすかは既定の ANSI コードページで違う: 932 (808) は CP932 の 2 バイトの字の全て、1252 (CI の Windows、guest/glyphadvance.golden) はそのうち U+0451 まで・U+2160 から U+2312・U+2500 から U+254B・U+3000 を除いたもので、除いた字は em の単位の幅をそのまま丸めた 17 画素。字の形と黒い箱は同じ。
- U+FF65 (半角の中点) だけは、面のファイルのグリフ (四角) でなく丸い点が返る。808 (932) では MS Gothic・MS PGothic・MS UI Gothic のどれでも、CI の Windows (1252) では MS PGothic は自分の四角 (guest/glyphhash.golden)。Windows が別のフォントの字を使うので、sake は形を答えずに止める。
- 太さ 700 と 900 は同じ形で、GetTextMetricsA の太さはどちらも 700。

## 字の前後の隙間と平滑化の形 (guest/textink.golden・textkeep.golden、CI の Windows、2026-12-22)

- GetCharABCWidths の仲間の前後の隙間は、字をどう描くかで変わる。画素の列に、白黒は真ん中の 1 点、灰色 (ANTIALIASED_QUALITY) は 4 つに分けた真ん中、ClearType は 6 つに分けた真ん中の、どれかが輪郭に入れば数える。
- 灰色と ClearType は、選んでいる面が 16 ビット以上のときだけ。浅い面では白黒になる。
- ただし ClearType の品質のフォントは、深い面で一度使うと、浅い面へ替えても他のフォントを選ぶまで ClearType のまま。同じフォントを選び直しても残る。灰色のフォントは残らない。
- ASCII だけの GetTextExtentPoint32W は、幅を一度読んだ後は、プロセスの中に覚えた幅で答えて最後のエラーを変えずにフォントを使わない回と、フォントを使って最後のエラーを 0 にする回がある。同じ exe を 30 回ずつ動かした 3 組 (2026-12-25) では、どの組も初めの 1 回だけがフォントを使い、ClearType が残るかは最後のエラーが 0 になるかと全ての回で一致した。DIB のハンドルの最上位のビットには依らない。sake はいつもフォントを使う。golden では、二度目からの寸法は ASCII でない字で読む (30 回とも同じ答え)。
- MS PGothic と MS Gothic (文字集合 128、高さ 26) を 32 ビットの面で使ってから 1 ビットの既定の面へ戻し、前後の隙間を読んだ (guest/textfade.golden、30 回とも同じ答え、2026-12-25)。GetCharWidth32W・GetCharABCWidthsW・GetGlyphIndicesW は、プロセスの中で初めて使う仮名と漢字でも ClearType が残る。GetTextExtentPoint32W・GetTextExtentExPointW・ExtTextOutW は、U+00B1・U+0391・U+0410・U+2026 などでは残る。U+3001・U+3042・U+30A2・U+4E9C・U+FF21・U+FF71 が混じると、ExtTextOutW では残らず、二つの寸法の関数では、同じ字を他の関数で前に使っていなければ残らないことがあり、使っていれば残る。sake は U+2026 を超える字を描くか寸法を読んだ後の、浅い面の前後の隙間を `UnsettledSmoothing` で断る (送り幅は変わらないので答える)。登録したフォントは、自分の持つ仮名でも残る (guest/textkeep.golden)。
- 埋め込みのビットマップのある大きさでは、ビットマップの無い字を白黒の列で測る。

## 文字の幅と文字列の寸法と、フォントの表 (guest/textwide.golden・textspan.golden・texttable.golden、CI の Windows、2026-12-22)

メモリのフォントと、MS Gothic・MS PGothic・MS UI Gothic (太字も) を 32 ビットの DIB に選んで測った。

- 番号の範囲: A の関数は両端の上のバイトが同じ範囲だけ (SHIFTJIS_CHARSET でなければ 0xFF まで)、W の送り幅は 0xFFFF まで、W の ABC は 0xFFFF を超える番号の下の 16 ビット。受け取れない範囲は ERROR_INVALID_PARAMETER。
- A の番号の上のバイトが 932 の先のバイトなら 2 バイトの字、他は下のバイトだけの字。字の無い番号 (0xA0・0xFD-0xFF・無い組) は U+30FB。
- GetCharWidthFloatA/W は画素の数の 16 分の 1 の値。GetCharABCWidthsFloatA/W は画素の数のまま。
- 面に無い字は、メモリのフォントなら 0 番のグリフ。機械のフォントなら、機械につないだ別のフォントの字。
- GetCharWidthI と GetCharABCWidthsI は、0 個なら DC を見ずに TRUE と FALSE。
- GetTextExtent の W の関数: 間隔が負でも、幅のある字は 1 画素は進む。空の文字列は DC を見ない。DC でないハンドルの最後のエラーは、ASCII だけの文字列なら ERROR_INVALID_PARAMETER。
- GetTextExtentExPointW: 最大の幅が負で収まる数の出力先があれば FALSE で最後のエラーは 0。収まる数の出力先が NULL なら最大の幅を見ない。
- GetFontData の表 0 は面の目録からファイルの終わりまで、表 ttcf は TTC のファイルの全体。表の終わりを過ぎる位置は GDI_ERROR。
- GetTextFaceW の答えは NUL も数えた長さ。GetTextFaceA は数えない。

## 文字列の描画の選択肢と進み (guest/textoutw.golden・textoutg.golden・textoutp.golden・textpace.golden・textpaceb.golden、CI の Windows、2026-12-22)

- 矩形が NULL の ETO_OPAQUE と ETO_CLIPPED は無いのと同じ。矩形の角の順は問わない。
- 進みの列は文字の幅を取り替え、SetTextCharacterExtra は列の進みにも足す。描画の進みは、足した値が正なら和、0 以下なら元の幅 (寸法の関数の「1 画素は進む」とは違う)。
- ETO_PDY は横と上への組。不透明の背景は一番上の行から一番下の行までで、右へ 1 画素広い。列が NULL の ETO_PDY は何もせず FALSE。
- TA_CENTER は幅の半分だけ左へ動かし、奇数の幅は大きい方の半分。
- TA_UPDATECP は ETO_PDY の縦の和も現在の位置に足す。
- 空でない文字列を描くと最後のエラーは 0。ETO_GLYPH_INDEX・ETO_IGNORELANGUAGE・ETO_PDY では変えない。

### 重なる文字の濃さ

- Windows の ClearType は、画素の三色の濃さを、横に並ぶ五つの標本の組の灯りの数 a・b・c・d・e (0 から 2) から決まる (a + b + c, b + c + d, c + d + e) の 115 通りの表で持つ。
- 負の進みで重なる文字は、描く順に、色ごとに濃さを足して 6 で止め、表に無い組は、三色の差の二乗の和の最も小さい組 (同じなら赤・緑・青の順に濃さの小さい組) に寄せる。
- 測った 211 通りの和の全てと、三つ以上の文字の重なりの全ての画素がこの規則と合う。115 の組のうち (2, 4, 2) と (2, 4, 3) も、12 の大きさで測った画素に現れた。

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

## 日本語版 Windows の字の並びの寸法 (guest/wizfont・wiztext・linkdraw・extfirst の .ja-golden、808、2026-12-22、体験版 c02c)

- "MS Sans Serif" はビットマップの書体で、高さ -11 と -12 は同じ 13 画素の像。ANSI の幅は 1252 の一バイトずつの幅の和 (二バイトの文字も分ける。
  0x81 の幅は 0)。
- UTF-16 で測ると、"MS Sans Serif" に無い日本語の文字は結んだ書体から借りる: 半角カナと漢字は MS UI Gothic の 10 画素の幅。記号・ギリシャ文字・
  キリル文字・罫線は文字ごとに違う書体の幅。
- ＭＳ Ｐゴシック の CP932 の文字は hmtx を大きさにした幅。大きさ 11・12・16 では 12 文字だけ、字の命令が幅を変える。対応の無い組と終わりの
  第一バイトは U+30FB の幅。文字セット 1 で作ると tmCharSet は 0x80。
- 最後のエラー: 空でない並びを測ると 0。ただし "MS Sans Serif" の ASCII だけの並びは、Windows が幅を覚えていれば変えない。プロセスの初めに
  測ると必ず 0 で、後は変えない (extfirst、3 回同じ)。先に他の測り方 (ＭＳ Ｐゴシック・既定のフォント・DrawTextW・ASCII でない並び) をすると、
  同じ実行ファイルでも実行のたびに 0 になったり変わらなかったりする (4 つの始め方を 3 回ずつ)。sake は「変えない」を選ぶ。
- 日本語版 Windows の既定のフォントで "a" を測ると 8 × 18 で、最後のエラーは毎回 0 (英語版 Windows は変えない)。

## 既定の 1x1 のビットマップ (guest/defdraw.golden、CI の Windows、2026-12-22)

- 作ったばかりのメモリの DC に描く関数は、線・矩形・転送・文字のどれも成功を返し、画素を変えない。GetPixel と SetPixel は 0xFFFFFFFF。
- 位置は進む。TA_UPDATECP の文字と LineTo は、描けるビットマップのときと同じ所へ移す。
- 文字のある TextOut は最後のエラーを 0 にする。矩形だけの ExtTextOut とグリフの番号の並びは変えない。

## 日本語版の MS Shell Dlg 2 (guest/shelldlg.ja-golden、808、2026-12-22、体験版 4907)

- 行の寸法は Tahoma: 上は 2049/2048、下は 423/2048 の em の倍 (四捨五入)。英字 (0x20 から 0x7E) の幅も Tahoma で、英語版 Windows の
  Tahoma と同じ。0x5C だけは円記号で、つないだ MS UI Gothic の幅になる。
- 日本語の字は同じ em の画素の数の MS UI Gothic の画素で、基線を揃えて描く。11 画素だけは 12 画素、13 画素だけは 15 画素の字になる。
  太さ 700 は太さ 400 より 1 画素ずつ広い。
- 正の lfHeight (行の高さ) では em が画素の整数にならず、上と下が負の lfHeight の寸法と違うことがある (26 は上 22・内側の余白 5)。
- DS_SHELLFONT のダイアログの基準の単位は 7 ポイントから順に 5x11・6x13・7x14・7x16、12 ポイントは 9x19。体験版 4907 の起動メニュー
  (275x108) のクライアントは 413x176。

## 楕円・弧と kikizake の lines の一致

Ellipse は枠とペンつきの塗りがパスの 4 つのベジェ + HFD + GIQ で幅・高さ 1..40 の実機掃引と一致し、PS_NULL の塗りも同じ範囲の実測表で一致する。kikizake lines の細いペンでは line/ROP2/style/rectangle/ellipse/roundrect/arc/pie/chord/arcto/polygon/fillrect/framerect/invertrect の各系列が全件一致する (roundrect/arc 系は win32k の float32 の角度とベジェ + HFD + GIQ の移植)。random 系列を含む lines.txt 673 ケースは全件一致する (太いペンと PS_INSIDEFRAME も実装済み)。
Arc/Chord/Pie/ArcTo は guest/gdiarc.golden の実機測定と三者一致する。径の角度は win32k の float32 の arctan 表、弧は円の象限ベジェを 28.4 固定小数点へ写して HFD で平坦化し、枠は GIQ、中は 28.4 の走査線。ArcDirection の反転と ArcTo の接続線・最終位置も実機掃引と一致する。

## 楕円領域と枠の無い楕円・丸い角の矩形 (guest/gdiellrgn.golden・roundrgn.golden、CI の Windows、2026-12-22)

CreateEllipticRgn・CreateRoundRectRgn の行ごとの区間と、枠のペンの無い Ellipse・RoundRect の塗る画素は、同じ一つの計算になる。

- 四つのベジェで作った楕円 (丸い角) を平坦化し、28.4 固定小数点の多角形として走査線で塗った行。ベジェの箱だけがペンのある図形と違う: ペンのある図形は 16l から 16r - 16、領域と枠の無い塗りは 16l - 4 から 16r - 28 (16 分の 1 画素)。
- 幅と高さが 1 から 40 の全ての組の行の表 (`crates/sake-gdi32/src/regions/elliptic/measured40.hex`、実機の掃引) と、900x1000 までの大きな楕円、132 通りの丸い角の矩形の全てで一致する。
- CreateRoundRectRgn は角を並べ直し、角の楕円の大きさは絶対値を取って矩形の大きさまでに切る。
- FrameRgn は、領域の点のうち、左右に幅、上下に高さだけ動かした領域の全てには入らない点を塗る。
- MaskBlt のマスクが NULL なら、全ての画素を前景の ROP だけで写す (模様の読み方も、その ROP の PatBlt と同じ)。

## 模様と網かけのブラシを並べる原点 (guest/brushorg.golden、CI の Windows、2026-12-22)

- SetBrushOrgEx の原点は、DC へ別のビットマップを選ぶと使われなくなり、模様は (0, 0) から並ぶ。GetBrushOrgEx の答えは変わらない。同じビットマップを選び直しても、ブラシ・ペン・フォントを選んでも変わらない。
- 使われるように戻すのは、GetBrushOrgEx の答えと違う値への SetBrushOrgEx と、RestoreDC。同じ値を置いても使われないまま。SaveDC の前に使われなくなっていても、RestoreDC の後は保存したブラシの原点から並ぶ。
- 既定のビットマップを選んでいる間に置いた原点も、次のビットマップを選ぶと使われない。
- 1・8・32 ビットの DIB と白黒の装置のビットマップで同じ。
- 別の DC に選んであるビットマップを選ぶと NULL で、選んでいたビットマップも原点も最後のエラーも変わらない。
- 32 ビットのプログラムの画像と色空間のハンドルは、同じ番号を作り直すごとに上位のバイトが 1 増え、半分の割合で最上位のビットが立つ。立つハンドルでは、選んである画像を選び直しても、別の画像を選んだときと同じく模様が (0, 0) から並び、選んである色空間への SetColorSpace は最後のエラーを 0 にする。立たないハンドルでは、選び直しは何も変えない (CI の Windows、画像 1・8・32 ビットと装置のもの各 1200 個、色空間 1200 個の全てで一致)。sake のハンドルは最上位のビットが立たない。ゲストは guest/lowhandle.h の LOW_HANDLE で、立たないハンドルを作って測る。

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

## 選択とオブジェクトの寿命 (guest/gdirandom.golden、CI の Windows、2026-12-25)

乱数の呼び出しの列 24 本 (960 手) と、選び直しの場面で確かめた。

- DC が選んでいるペン・ブラシ・フォント・ビットマップを DeleteObject で消すと TRUE で、GetCurrentObject も GetObjectA も前のまま答える。
  選んでいる DC が無くなると消える。SaveDC で積んだ状態も選んでいるうちに入り、RestoreDC で戻せばまた選ばれる。
- 選んだまま消したものをもう一度消すと TRUE、消えた後なら FALSE。どれも最後のエラーを変えない。
- 選んだまま消したペン・ブラシ・ビットマップは、選び直せる。フォントは、今選んでいる DC でも NULL を返して選べない。
- 選んだまま消したビットマップを外す SelectObject は、そのハンドルでなく、DC を作ったときのビットマップを返す。ペン・ブラシ・フォントは消したハンドルを返す。
- 消えたものを選ぶと、最後のエラーを変えずに NULL。DC が消えていても同じで、生きたものを消えた DC に選んだときだけ ERROR_INVALID_PARAMETER になる。
- DeleteDC で消した DC への GetCurrentObject・SaveDC・RestoreDC・DeleteDC は、最後のエラーを変えずに 0。
- 消えたハンドルの GetObjectType は、ハンドルの表の同じ場所を次のオブジェクトが使うまで前の種類を返すので、記録に入れていない。
- 消えたブラシを選んだ直後に GetCurrentObject(OBJ_BRUSH) だけを呼ぶと、消えたハンドルが返る。その前に GetObjectType(DC) と OBJ_BITMAP・OBJ_PEN の
  GetCurrentObject を呼ぶと、前のブラシが返る。どの呼び出しで戻るかは分けて測っていない。sake はいつも前のブラシを答える。

## 測定済みの GDI 規則 (2026-02 セッション群で確定・コミットに分散)

- TransparentBlt/StretchBlt 拡大: 中央サンプル floor((2x+1)·sw/(2·dw))。StretchBlt 縮小: BLACKONWHITE=AND・WHITEONBLACK=OR・COLORONCOLOR=中央1画素・HALFTONE は下の節
- PlgBlt: 逆アフィンを整数の有理数演算で (床への除算 floor_div、clippy の浮動小数点禁止を回避)
- GradientFill: 16bit 道は切り捨て補間、8bit は上位バイト。番号検査は off-by-one で寛容 (>nvertices でのみ FALSE)
- LineTo: 終点を含まない・位置は終点へ・浅い線は主軸に進め、従軸は有理数の位置を絶対の座標で真ん中ちょうどを下に丸める (ceil(v−1/2))。ROP2=0 は白。CreatePen の破線の消灯は OPAQUE で背景、ExtCreatePen/PS_ALTERNATE の消灯は塗らない
- PolyBezier/PolyBezierTo: 曲線は 28.4 固定小数点の hybrid forward differencing で平坦化し、頂点の間は grid intersect quantization (画素の菱形を横切るか、終点の菱形は外す) の化粧線で結ぶ。PolyBezier は 3n+1 個、PolyBezierTo は 3n 個の点が要る。
- Rectangle: 逆転は正規化。塗りは [l, r−1)×[t, b−1) で右と下の縁を除き、枠は角を結ぶ閉じた折れ線。PS_NULL では左と上の縁にブラシが残る
- Polygon の塗り: 走査線は整数の行 y。辺は min(y1,y2)≦y<max(y1,y2) で数え、x は [ceil(lo), ceil(hi)) — ちょうどの右端は外す
- FillRect は逆転を正規化、FrameRect は逆転で FALSE・何も描かない、InvertRect は正規化
- 実機測定の手順: このマシン自体が Windows 実機。sake-testkit でビルド後に  を直接実行するだけ (終了コード 42 が正常)。ssh は要らない
- プローブ定式: 位置符号 0x40+x・bottom-up DIB の device 行 0 は memory 行 height−1・登録4箇所+def+空golden・実機測定が唯一の権威 (kikizake golden は別マシンでズレることがある)

## 点線の枠 DrawFocusRect (guest/wizlist.ja-golden、2026-12-22、808、体験版 c02c)

- 論理の矩形の枠の、x + y が奇数の画素に、背景の色との排他的論理和をとる。文字の色が黒の DC で測った。答えは TRUE で、最後のエラーは変えない。

## 標準のフォントの論理フォント (guest/stock.golden は CI の windows-2025、stock.ja-golden は日本語版の 808)

値は LOGFONTA の高さ・幅・太さ・文字集合・ピッチと族・名前。ペン・ブラシ・パレット・ビットマップは二つの版で同じ。

| 番号 | 英語版 (1252) | 日本語版 (932) |
| --- | --- | --- |
| OEM_FIXED_FONT | 12・8・400・255・0x31・Terminal | 18・8・400・128・0x01・Terminal |
| SYSTEM_FONT・DEVICE_DEFAULT_FONT | 16・7・700・0・0x22・System | 18・8・400・128・0x02・System |
| SYSTEM_FIXED_FONT | 15・8・400・0・0x31・Fixedsys | 18・8・400・128・0x01・FixedSys |
| DEFAULT_GUI_FONT | -11・0・400・0・0x00・MS Shell Dlg | -12・0・400・128・0x00・MS UI Gothic |

## 点の文字の標準のフォント (guest/stockfont.golden は CI の windows-2025、stockfont.ja-golden と gditext.ja-golden は日本語版の 808、2026-12-23、16 ビットの SkiFree)

- OEM_FIXED_FONT・SYSTEM_FONT・SYSTEM_FIXED_FONT の寸法・幅・画素は、英語版では vgaoem.fon・vgasys.fon・vgafix.fon、日本語版では vga932.fon・jvgasys.fon・jvgafix.fon の FNT (版 0x300) の値と同じ。
- 日本語版の 2 バイトの字は MS ゴシックの 16 画素の像で、上がりを揃え、幅は 16。文字の無い対と、続くバイトの無い先のバイトは U+30FB。
- 英語版の 0x81・0x8D・0x8F・0x90・0x9D は何も描かず幅 0。GetCharWidth32A だけは既定の字の幅を答える。
- 日本語版の 0 と 0x0D は GetCharWidth32A で 0。OEM_FIXED_FONT と SYSTEM_FONT の 0x80 は、つないだ別のフォントの字で、幅は 5。
- TEXTMETRICW の最後の字は、英語版では表の字の一番大きい番号、日本語版では 0xFFFF。

英語版の SYSTEM_FONT の W の関数と文字の間隔 (guest/westfont.golden、CI の Windows、2026-12-22):

- GetCharWidth32W の 255 までの答えは同じ番号のバイトの幅で、先は全て既定の字の幅 4。
- 文字の間隔は、足した幅が正の文字だけに足す。足して 0 以下になる文字は元の幅のまま。登録したフォントが 1 画素を残すのと違う。
- 文字の間隔が 0 のとき、文字列の長さの中の字の無い番号は、機械につないだ別のフォントの字の幅になる。0 でなければ表の幅 4 を使う。
- GetTextExtentExPointA/W の負の最大の幅は、限りの無い幅。登録したフォントと機械のフォントの W の関数は FALSE を返す。
- GetTextCharset は 0 で、FONTSIGNATURE は全て 0。

## 白黒と色の間の転送 (guest/monoblt.golden、CI の Windows、2026-12-22)

- 白黒から色へは 0 を文字の色、1 を背景の色にする。色から白黒へは背景の色と等しい画素だけが白。

## 色空間 (guest/colorsp.golden・colorspw.golden、CI の Windows、2026-12-22)

- 種類が sRGB か Windows の色空間なら、端点とガンマは覚えず sRGB のプロファイルの道筋を答える。プロセスで初めてその名前を求める呼び出しだけ、最後のエラーが 2 になる。
- GetLogColorSpaceA は名前の NUL より後ろの入れ物に触らない。GetLogColorSpaceW は 0x24C バイトの全てを書く。
- 消した色空間は GetObjectType の種類だけ残り、選べず、GetObjectA は 0。

## 色表のある面の色の番号 (guest/dibnear.golden・dibdither.golden、CI の Windows、2026-12-22)

描き方と面のビット数で、色から番号を選ぶ規則が違う。

- 8 ビットの面へ、色表のある画素の転送・一色のブラシ・SetPixel・大きさを変える StretchBlt と StretchDIBits: 赤・緑・青の差の二乗の和が最も小さい色の、最も小さい番号。
- 8 ビットの面へ、直の色 (16・24・32 ビットと装置のビットマップ) の画素から写す BitBlt・SetDIBits・SetDIBitsToDevice・同じ大きさの StretchBlt と StretchDIBits と模様のブラシ: 各色の上の 5 ビットだけを使う 32768 ますの表。色表の色のあるますは、ますの真ん中 (下の 3 ビットが 100) に最も近い、そのますの色。8 つの色表の、色のある全てのますで一致する。
- 直の色で、色の無いますの番号は、CI の Windows でも定まらない。sake はこのますを `DirectColorOffTable` で断る。
  - 7 つの色表 (乱数・灰色・立方体・三色・一色・赤だけ・十六色) で 32768 ますの全ての番号を 2 回ずつ (65536 個) 読み、色表を同じ順に使うゲストと逆の順に使うゲストで比べた。同じ色表なのに違った番号の数は、順に 1696・23646・2172・59292・17208・59442・23498。
  - 逆の順の答えには、番号の代わりに環境変数の文字 (UTF-16 の `ENABLE` やフォルダーの名前) が並ぶ所がある。初期化していないメモリをそのまま番号として使っているので、前に動いた処理の中身で答えが決まる。
  - 同じ順で走らせた 3 回は全てのますで一致したが、別の処理を挟んだ dibnear の同じ色表では答えが変わった。
- 4 ビットの面: どの描き方でも最も近い色 (16 ビットの画素は上の桁を下へ繰り返して広げる)。
- 1 ビットの面の一色のブラシ: 色表にちょうどある色はその番号、白は白に近い方、他はもう一方。
- 1 ビットの面と白黒のビットマップの網かけのブラシ: 背景は近い方の番号、線は背景と色が違えば必ずもう一方 (灰色の背景では黒い線が白くなる)。
- 1 ビットの面と白黒のビットマップへの、色の模様のブラシ: 16x16 のしきい値の網かけ。位置は模様の中の位置を 16 で割った余り。明るさは、赤・緑・青をそれぞれ 16 ビットの表 (全部で 65535) で引いた和の上の 8 ビットで、しきい値以上なら白に近い方、他は黒に近い方の番号。16 ビットの画素は下の桁を 0 にして引く。
  - DC の文字の色と背景の色が同じなら網かけにならない。1 ビットの DIB は最も近い色の番号、白黒のビットマップは CBM_INIT と同じ規則 (色表のある画素は白に最も近い番号、直の色は真っ白) の画素だけが白。
  - 表の求め方: 1024x1024 の模様に 1048576 色を並べ、しきい値の 256 か所の全てに当たるようにずらして 256 回塗り、16777216 色の全ての白い画素の数を測った。数が変わる境から線形計画で三つの表を解くと、整数の値が一通りに決まり、全ての色で数が一致した。
  - 表の形は、三色とも、値を 14 から 247 の範囲で 0 から 1 に直して約 1.325 乗し、赤 0.299・緑 0.587・青 0.114 を掛けたものに近い。
- 1 ビットの模様のブラシ (装置の白黒のビットマップ、1 ビットの DIB セクション、1 ビットの詰めた DIB) を 1 ビットの面へ塗る (guest/monotile.golden): 二つの色を上の表で明るさ (0 から 255) にし、模様の上でならしてから、同じしきい値で比べる。ならしは、隣り合う 2x2 の画素を左上から順に見て、斜めに同じ (市松の) 所だけを直す。
  - その市松が左右の両側か上下の両側へ一画素ずつ続いていれば、4 画素を二つの明るさの平均 (半分は上へ) にする。前に直した値も置き換える。
  - 続いていなければ、明るい方の 2 画素をそれぞれ (今の値 × 12 + 暗い方 × 2 + 境の先の横と縦の 2 画素 + 8) ÷ 16 にする。境の先の画素は、暗い 2 画素のそれぞれを、直す画素から見て越えた次の画素。
  - 模様の端では反対側へ回らず、端の画素を軸に折り返して読む。
  - 求め方: 17x17 の升を 16x16 個並べた 272x272 の模様は、升の同じ画素が 256 か所のしきい値の全てに一度ずつ当たるので、白い画素の数が明るさを表す。乱数 150 個と、一部を反した市松 90 個の模様を塗り、升の端から 3 画素以上内側の 29040 画素の明るさが全てこの規則と一致した。端の折り返しも、端を含む数が 30 個の模様で全て一致した。
- 8 ビットより浅い面では、模様の行の始まりは混ぜ方によらず、原点からの差を符号なしの 32 ビットと読んだ余り。

## パスの記録と、弧の終わりの位置 (guest/gdipath.golden、CI の Windows、2026-12-25)

- 記録の間は面に何も描かない。Rectangle・Ellipse・RoundRect・Chord・Pie・Polygon は閉じた輪郭を、Polyline・PolyBezier・Arc は開いた輪郭を足す。
- LineTo・PolylineTo・PolyBezierTo・ArcTo は、最後の輪郭が開いていて今の位置で終わるならそこに続ける。その輪郭の後で MoveToEx をするか写像の写し方を変えると、同じ点からでも新しい輪郭を始める。線の続かない MoveToEx はパスに点を残さない。
- ArcTo の後の位置は弧の終わりの 28.4 の装置の点で、GetCurrentPositionEx はそれを切り捨てた画素の論理の点を返す。続く線は 28.4 の点から引く。ただし記録していないときの 1 画素の実線の LineTo は、切り捨てた画素から引く。太いペンと破線は 28.4 の点から引く。
- ArcTo の後で写像を変えると、GetCurrentPositionEx で聞いてあればその論理の点から続け、聞いていなければ 28.4 の数をそのまま論理の点として続ける (36.94, 11.75 の終わりが 591, 188 になる)。写像を元に戻しても同じ。
- 同じ原点を設定し直しても写像の変更に数えない。
- パスの状態が違うときの FALSE と GetPath の -1 は最後のエラーを変えない。BeginPath・EndPath・AbortPath・CloseFigure・FlattenPath・SetMiterLimit は NULL の DC でエラー 6、GetPath と GetMiterLimit は NULL でもエラーを変えない。
- Polyline・Polygon の 0・1 個の点と、PolyBezier・PolyBezierTo の合わない数はエラー 87 で FALSE。負の数はエラーを変えずに FALSE。PolylineTo の 0 個は TRUE。
- SetMiterLimit は 1 より小さい値を断り、NaN は受け入れる。

## できたパスを塗る・なぞる・領域にする関数と AngleArc (guest/pathfill.golden・guest/anglearc.golden、CI の Windows、2026-12-25)

- StrokePath・FillPath・StrokeAndFillPath・PathToRegion・SelectClipPath は、できたパスが無ければ最後のエラーを変えずに 0 を返し、NULL の DC ならエラー 6。使ったパスは無くなる。SelectClipPath の知らないモードは、パスもエラーも変えずに 0。
- 輪郭の無い空のパスでは、描く三つは TRUE、PathToRegion と SelectClipPath は 0。どれもパスは無くなる。
- 塗りと領域は全ての輪郭を閉じ、描くときの塗り方・ブラシ・ペンを使う。原点の変更はできたパスに効かない。StrokeAndFillPath は開いた輪郭も閉じてなぞる。
- 破線の位相は輪郭ごとに 0 から始まる。MoveToEx の後の数え直しの印は残り、次の LineTo は 0 から始まる。
- ペンが PS_NULL なら、パスに記録する Ellipse・RoundRect・Arc・Chord・Pie も、面に描くときと同じ「枠を引かない図形」の箱から作る。Rectangle は変わらない。
- AngleArc は半径を符号つきで読み、負か、円の端の座標が 32 ビットに入らなければエラー 87 で FALSE。端を 28.4 にしたときに 32 ビットを越える分は折り返す。

## 太いペン (guest/widenpath.golden・guest/widendraw.golden・guest/widenscatter.golden・guest/widenblend.golden、CI の Windows、2026-12-25)

- 太いペンの形は 28.4 の点の輪で、WidenPath が返す輪と、図形を太いペンで引いて塗る形は同じ。開いた輪郭は一つ、閉じた輪郭は二つの輪になり、WINDING で塗る。
- 丸いペンの先は、太さ 6 までは表の多角形、7 からは円の曲線を折れ線にした多角形。CreatePen の太いペンは破線の種類でも実線になる。
- 継ぎの長さの限りは、画素へ切り捨てた長さを SetMiterLimit の値と太さの半分に比べる。四角い端の延長は、向きの長さで割って最も近い 1/16 画素に丸める。
- 曲線の端の向きは制御点への向き。制御点が端と重なるか、曲線が一本の線になるときは弦の向き。
- 太さ 1 でも幾何のペン (ExtCreatePen の PS_GEOMETRIC) は形を塗り、弧の後の LineTo は画素に丸めない点から始まる。
- 太いペンとブラシを一緒に使う図形は、中のうちペンの跡に入らない画素だけをブラシで塗り、どの画素も一度だけ混ぜる。R2_COPYPEN なら曲線を折れ線にしてから跡を作り、他の混ぜ方なら曲線のまま作る。
- 16 ビットの面の R2_NOTCOPYPEN で奇数の x が白になる規則は、太いペンとブラシを一緒に使う図形には無い。中空のブラシの図形にはある。
- GetPath は、装置の点を写像の行列 (単精度) の逆で論理の点に戻す。

## 伸縮と世界の変換の下のパスの記録 (guest/pathmap.golden・pathbare.golden・pathstate.golden・mapbig.golden・mapmove.golden、CI の Windows、2026-12-25)

- GM_COMPATIBLE の点は LPtoDP と同じ画素に丸めて記録する。GM_ADVANCED の点は、世界の変換が恒等でも 1/16 画素に丸めて記録する。
- GM_COMPATIBLE の図形の箱は、写した二点を並べ直してから、GM_COMPATIBLE の描画と同じく右と下の 1 画素を落とす。GM_ADVANCED の箱は右と下の縁も含む。
- GM_ADVANCED の箱は、並べ直した論理の矩形の三つの角を写した平行四辺形。幅か高さが 0 の箱も記録し、GM_COMPATIBLE では何も記録しない。
- 弧の始まりと終わりの角度と、RoundRect の角の比は、写す前の論理の矩形で測る。幅か高さが 0 の矩形では、どの点の角度も 0。
- AngleArc の円の箱は、論理の中心から半径だけ離れた二つの角を写したもの。GM_COMPATIBLE でも並べ直さず、縁も落とさない。
- 一度でも世界の変換を変えた DC は、GM_COMPATIBLE に戻しても箱を平行四辺形で記録する (点は画素に丸める)。変換を恒等に戻しても続き、SaveDC と RestoreDC はこの状態も戻す。
- ペンが無い (PS_NULL) とき、三つの角がどれも画素の上にある箱は、外側へ 4/16 画素ずつ広がる。GM_COMPATIBLE の、縁を落とすと幅か高さが 1 画素になる箱は何も記録しない。
- 写像の計算は単精度で、最も近い整数 (ちょうど半分は 0 から遠い方) に丸める。32 ビットの Windows も 64 ビットの Windows も、2^32 未満の結果は 32 ビットに折り返し、2^32 以上の結果は 0 になる。
- 伸縮も回転も無い写像の DPtoLP は、1/16 画素に丸めた平行移動を引いて切り下げる。GetPath は、1/16 画素の点を最も近い画素に丸めてから同じ計算で戻す。

## 回転の下の PatBlt と、負の幅・高さの転送 (guest/patworld.golden、CI の Windows、2026-12-25)

- 回転か傾けのある世界の変換の下の PatBlt は、左上・右上・左下の角を 1/16 画素に丸めて写し、四つ目の角は三つから作った平行四辺形を、パスの塗りと同じ走査で塗る。GM_COMPATIBLE に戻した DC でも 1/16 画素のまま。ROP とブラシは画素の選び方を変えない。
- 回転も傾けも無ければ、二つの角をそれぞれ画素に写した矩形を塗る。
- PatBlt と BitBlt の負の幅・高さは、点の反対の側の矩形。BitBlt は転送元の矩形も同じだけ動き、画素の並びは裏返らない。
- 転送元を使わない ROP の BitBlt は PatBlt と同じ画素を塗る。点と幅の和が 32 ビットからあふれて折り返すときも同じ。

## 破線の太いペンと利用者の模様 (guest/gdiwidedash.golden、CI の Windows、2026-12-26)

- ExtCreatePen の幾何のペンの破線は、太さ w を単位に、DASH が点灯 3・消灯 1、DOT が 1・1、DASHDOT が 3・1・1・1、DASHDOTDOT が 3・1・1・1・1・1。丸と四角のキャップでは点灯が 1 単位短く、消灯が 1 単位長い。PS_USERSTYLE の長さは画素で、キャップで縮まない。奇数個の並びは二周目で点灯と消灯が入れ替わる。
- 点灯の区間ごとに端を持つ一つの輪になる。区間が角をまたげば折れ目でつながる。長さ 0 の区間も端を置く。位相は輪郭ごとに 0 からで、続く LineTo にも持ち越さない。
- 閉じた輪郭で、終わりの点灯が切れれば始まりの区間とつなぎ、輪はつないだ点の左の側から始まる。全体が最初の点灯に入れば閉じた輪郭のまま。丁度終わる点灯はつながない。
- 線の長さは、端の差の各成分を画素へ切り下げてから測る (点は実際の線の上に比で置く)。長さは画素の 1/65536 の刻み。曲線は折れ線にした後の線で測る。
- 化粧のペンの PS_USERSTYLE は長さ 1 が 3 画素で、続く LineTo に位相を持ち越す。0 の長さは置けない (87)。
- 長さの無い輪郭は、破線のペンでも実線と同じ点になる。
- 整数の点を 12 本結ぶ乱数の折れ線では、切る点が 1/16 画素の丸めの真ん中のすぐ近くに来ると、Windows の丸めの向きが上の長さの規則と合わないことがある (違いは 1/16 画素)。長さの刻みを 1/65536 画素から 1/4294967296 画素へ細かくすると切る点が変わる輪郭は、描かずに止める (`Gdi32Case::UndecidedDash`)。測った中で違った折れ線は全部この条件に入り、guest/gdiwidedash.golden の形はどれも入らない。

## 破線のペンの位相 (guest/gdidash.golden、CI の Windows、2026-12-25)

- 破線の位相は引いた画素の数で、描画の間で持ち越す。向きは引く順で、面の外の画素も数える。
- Polyline・PolyBezier・Rectangle・Polygon・Ellipse・RoundRect・Arc・Chord・Pie は 0 から数え直す。LineTo・PolylineTo・PolyBezierTo・ArcTo は続ける。PolyPolyline と PolyPolygon は一つの図形ごとに数え直す。
- 図形の枠の長さも、後に続く線の位相に入る。Rectangle の枠は右上の角から反時計回り。
- MoveToEx は、次に続ける線の位相を 0 に戻す。Rectangle・Arc・Chord・Pie を挟んでも戻るが、他の図形を挟むと、その図形の後から続く。
- 別のペンを選んだだけでは位相は変わらず、そのペンで描くと (PS_NULL でも、幅が 0 の Rectangle でも) 0 に戻る。選び直しても描かなければ残る。PatBlt はペンを使わない。
- SaveDC と RestoreDC は位相も戻す。
- CreatePolyPolygonRgn は全ての多角形を一つの図形として塗る (guest/rgnpoly.golden)。負の数の多角形は塗り方より先に ERROR_INVALID_PARAMETER。
  多角形が 0 個か、知らない塗り方か、点か数が読めなければ、最後のエラーを変えずに NULL。点が 2 より少ない多角形は、点と数の全てが読めたときだけ
  ERROR_INVALID_PARAMETER で NULL (guest/gdibadptr.golden の cpprgn)。
- CreateEllipticRgnIndirect は CreateRectRgnIndirect と同じく、矩形を 4 語目から読んで読めなければ access violation (guest/gdibadptr.golden の ceri)。

## GradientFill の三角形 (gradtri.golden、CI の Windows、2026-12-25)

式は `sake_raster::gdi::gradient` にある。Windows の win32kfull の手順を読んで (クリーンルーム)、記録の全行で確かめた。

- 色は 64 ビットの固定小数点。歩みは `floor(勾配 × 2^48 / 面積)` で、画素は足し込みの上の 8 ビット。
- 起点は上の頂点で、丸めの半分を足す。水平な上の辺の行だけは半分を足さないので、ちょうどの値は一つ下になる。
- 使う頂点を囲む矩形の幅か高さが 0x4000 以上なら、辺が 0x4000 を超える三角形を単精度の中点で分ける。作業場所
  (頂点 +28、三角形 +56) を超えるとそこで打ち切る (座標 ±2^27 の三角形は TRUE で何も描かない)。
- 座標が ±2^27 の外なら FALSE。番号が頂点の数以上の要素があれば、何も描かずに FALSE (矩形は超える番号で FALSE)。
- 戻り値は、最後に clip に掛かった三角形に面積があったか。赤・緑・青の 0xff00 を超える値は 0xff00 になる (アルファは変えない)。

## GradientFill の矩形と直接の色の DIB (gradrect.golden、CI の Windows、2026-12-25)

式は `sake_raster::gdi::gradient` (`rectangle`・`Ink`) にある。

- 矩形の歩みは `floor((終わり - 始め) × 2^40 / 長さ)` を足し込む。割り切れない長さでは、ちょうど次の値になる位置が
  一つ下になる。三角形と同じ 64 ビットの足し込み (8 ビット上) として持つ。
- 24 ビットは各色の上の 8 ビット。16 ビット (5-5-5・5-6-5) は矩形も三角形も、4x4 の並びのしきい値を足して切り捨てる。
  並びの起点は面の左上で、切り抜き・ビューポートの原点・下から上の DIB のどれでも変わらない。

## GradientFill の色表の DIB と白黒のビットマップ (gradpal.golden、CI の Windows、2026-12-25)

- 1・4・8 ビットの DIB は、位置の 16x16 のしきい値を 3 色に同じだけ足して段にし、色表の逆引きの表で番号にする
  (`sake_raster::gdi::gradient` の `Dither`、`sake_raster::gdi::colormap`)。しきい値の起点は面の左上。
- 4・8 ビットは各色 0・128・255 の 3 段。8 ビットで DC に CreateHalftonePalette のパレットを選ぶと 51 刻みの 6 段。
  1 ビットは 2 倍のしきい値で 0 か 255。
- 逆引きの表は Windows の作り方に欠けがあり、色表の色から離れたますは書かれない。そのますの番号は前のメモリの内容なので、
  sake は `GradientColorOffTable` で断る。
- 装置の白黒のビットマップには何も描かれない (矩形も三角形も TRUE で画素は変わらない)。

## 装置のビットマップの上の 8 ビット (guest/ddbtops.golden、CI の Windows、2026-12-22)

- 画面と互換のビットマップは 32 ビットの DIB と同じに上の 8 ビットを持ち、ROP はその 8 ビットにも働く。ブラシとペンと SetPixel の色の上の 8 ビットは 0。

## 資源のビットマップ LoadBitmapA (loadbitmap.golden、英語版 Windows)

- 中身の詰めた DIB を画面と同じ 32 ビットの装置のビットマップにする。上から下の DIB は NULL (最後のエラーは変えない)
- 色表は biClrUsed (0 なら 2^ビット数) の項目 (CORE は 2^ビット数)。画素は色表の後から読み、資源の外のメモリも読む
- 5・6 ビットのチャンネルは上のビットを繰り返し、10 ビットの BI_BITFIELDS は上の 8 ビット
- 32 ビットの BI_RGB の上の 8 ビットは装置のビットマップに残り GetBitmapBits で読める
- RLE は biSizeImage バイトの符号を読み、書かれない画素は黒

## HALFTONE で補間する大きな元画像の整数倍拡大 (guest/halftaps.golden、guest/halftaps.ja-golden)

日本語 Windows x86、CP932、32 ビットのトップダウン DIB 同士の SRCCOPY。元は 64×48 の乱数画像。縦横の倍率を独立に 2〜8 倍とした。ゲストは 13 組について、左上 8×8 に入る上端 8 画素と対角線の残り 7 画素を出す。手元の 30 回と CI の Windows Server 2025 x86 (CP1252) は 2,618 バイトすべて一致した。以下は補間を選んだときの規則。

各成分の元の値を c とし、上下左右との差を足して `c + floor((4c−左−右−上−下)/8)` を 0〜255 に収める。隣を読むときは端の値を繰り返す。どの段階で端を延ばすかと、どちらの軸を先に丸めるかが倍率で変わる。

- **両軸とも 2〜5 倍**なら、上下端の外側は元画像を延ばしてから鋭くし、左右端は鋭くした後の列を繰り返す。縦、次に横の順で、前・現在・次の 3 成分の重み付き和に 16 を足して 5 ビット右へずらす。各軸で一度ずつバイトにする。
- **少なくとも一方が 6〜8 倍**なら、上下左右とも鋭くした後の端を繰り返す。横、次に縦の順で、各軸の重み付き和に 4096 を足して 13 ビット右へずらす。両軸とも、下の「一方が伸びて他方が縮むとき」の伸びる軸と同じ 8192 分の重みを使う。2 倍は線形補間で、3〜5 倍の軸にもこの場合は次の表を使わない。

両軸が 2〜5 倍のときに使う重みを、元の 1 画素から出す順に並べる。

| 倍率 | (前, 現在, 次) の重み |
| --- | --- |
| 2 | (8,24,0) (0,24,8) |
| 3 | (12,20,0) (2,28,2) (0,20,12) |
| 4 | (12,20,0) (6,24,2) (2,24,6) (0,20,12) |
| 5 | (13,19,0) (6,25,1) (3,26,3) (1,25,6) (0,19,13) |

同じ実機で別途、元画像 8 枚と倍率 49 組の全画素を照合した。2〜5 倍の 16 組は 4,816,896 画素、残る 33 組は 75,866,112 成分で差が無かった。非整数倍率、9 倍以上、別のビット深度はこの測定からは分からず、大きな元のそれらの拡大は sake が断る。

## StretchBlt と StretchDIBits の HALFTONE (guest/halfstretch.golden、808、2026-12-25)

24・32 ビットの面どうしで SRCCOPY のときの規則。大きさ 1〜16 の 13,774 通りで 808 の出力とバイトまで一致することを確かめた (golden はその小さい組)。

- 色は B・G・R ごとに計算し、結果の上の 8 ビットは 0。
- 元の 2×2 の市松 (対角の 2 画素が同じで、二つの対角が違う) は先にならす。元が 2304 画素を超えるか、どれかの軸が急な縮小 (3×先+2 ≦ 2×元) ならならさない。市松の 4 画素は、行か列の両隣も市松なら二色の平均にし、そうでなければ明るい方の対角の画素を (12p+周りの 4 画素+8)>>4 にする (端は折り返す)。
- 伸びる軸と同じ大きさの軸は、元の ((2o+1)×元−1)÷(2×先) の一画素。
- 縮む軸は、覆う長さの累積を 8192 に切り分けた重みの箱の平均。鋭さは、隣の出力との差の和を一度だけ下げて足す。両軸が縮むときは、横の平均を最も近いバイトにしてから縦を足し、四つの隣との差の和を >>3、最後に >>13。一軸だけなら、重みの積の和に差の和を >>2 して足し、>>26。
- 一方が伸びて他方が縮むときは、弱い伸縮 (半分より強い縮小も急な縮小も無く、先の面積が元より小さくない) なら一画素を選ぶ (縮む軸は覆う範囲の右端の手前の中央)。それ以外は縮む軸を畳み、両軸を (6v−左−右)÷4 で鋭くし (縮んだ軸が先)、伸ばす軸は、ちょうど 2 倍なら線形補間、他は覆う面積で先の解像度にしてから、中央からの距離 u の核 (x=1−u を半画素の内側は 1/√2 乗、外側は √2 乗) で均して 8192 の分け前にする。
- SRCCOPY でない ROP では HALFTONE の平均をせず、中央の一画素を選ぶ。COLORONCOLOR の「1 画素だけ伸縮するときは末尾を繰り返すか落とす」特例も無い。
- 元が 2304 画素を超える拡大では、Windows が元の色で一画素の複製か補間かを選ぶ (下の halfposition・halfrows・halftaps の節)。sake は縦横とも 2 から 8 の整数倍の拡大を扱い、他は断る。

## HALFTONE の拡大で色を置く位置 (guest/halfposition.golden)

32 ビットのトップダウン DIB のメモリ DC で、StretchBlt に HALFTONE と SRCCOPY を指定する。元の 64×48 を 128×96 に拡大し、左上 3×3 を読む。先頭 148 画素は添字 i に対して 0x010000+i とし、0・1・64・65 番を黒・青・緑・赤に置き換える。残りは黒で、各回 1 画素だけを変える。出力の各行は変更する添字と色、戻り値、上から行ごとの 9 画素。

- 0x8090ab を添字 895 (63,13) に置くと出力 (1,0) の青は 64。896 (0,14) と 3071 (63,47) では 0。前者は補間し、後二者は一画素を複製する。
- 添字 148 (20,2) では 0x010000 と 0x040404 で補間し、0x010001・0x020002・0x030303 で複製する。いずれも 149 色になる。

基準は windows-2025、x86、CP1252、GPU なし。手元の Windows 10.0.26300、x86、CP932、実 GPU 搭載機でも 30 回、全 12 行が基準と一致した。別の自作プローブでは、幅 W が 32 から 96、R = floor(2304/W)+1、高さ H が R に 1・2・4・8・16・32 を足した値のとき、先頭の色数を floor(W×R/16) とし、同じ作り方で 0x8090ab を追加した。上から 0 始まりで H−R+ceil(R/16) 行目の直前の行の両端は補間、その行の両端は複製だった。追加なし・先頭の色列の直後・末尾も含め計 2730 条件を 30 回確認した。この掃引は手元だけの実測で、ゲストは 64×48 の 10 例に絞った。任意の配色の判定と他の倍率は測れていない。

手元の追加測定（同じ x86、CP932 のメモリ DC）で、色が先頭に集まる場合の数え方を調べた。RGB の R と B が等しければ `c & 0xfcfcfc`、異なれば `c` を使い、重複を除く。上の 64×48 の先頭では 148 種まで複製し、149 種から補間した。たとえば 0x010001・0x020002・0x030303 は黒と同じになり、0x010000 と 0x040404 はそれぞれ別になる。

- 添字 13 と 148 をそれぞれ RGB 各成分 80〜83 の 64 色から選ぶ 4096 通りで、R と B が等しい 16 色同士の組と、残る 48 色が自身と組になる場合だけ複製した。
- 左上の黒・青・緑・赤を固定し、残りを先頭から順に疑似乱数、R=B、R=B かつ R<32・G<128、隣接色の下位ビットを変える列の 4 系列で埋めた。計 512 シードで上の分類が 146〜151 種となる 3947 条件の判定がすべて一致した。両試験とも 30 回の出力が一致した。
- これは補間するかの判定だけを調べたもの。画像全体の色を一度に数えると、上の添字 895 と 896 の違いを説明できない。離れた色の列を数える範囲と任意の中間色の画素値はこの測定からは決まらない。[測定の記録](https://github.com/komodaru/kikizake/issues/655#issuecomment-8091619186)。

## HALFTONE で新しい色が現れる行 (guest/halfrows.golden)

上と同じ 32 bpp の上から下の DIB、縦横 2 倍、左上 3×3 の切り抜きで、補間に切り替わる条件を測った。W は元の幅、H は元の高さ。W が 32〜96、R = floor(2304/W)+1、H が R+1〜R+32 の範囲で試した組では、次の手順が実測と一致した。

1. L = floor(W×R/16) とし、空の色集合を用意する。赤と青が等しい色だけ各成分の下位 2 ビットを落とし、それ以外は RGB 値をそのまま使う。
2. 上から行をたどり、行の左から初出の色を最大 L 種まで集合に入れる。L+1 種目を見つけたらそれを入れず、その場で走査を終える。
3. 調べた行のうち、集合に 1 色も追加できなかった行を数える。途中で止めた行も含む。これが H−R 以下なら補間、超えれば 1 画素の複製だった。

64×48 なら R=37、L=148、H−R=11。L に達しなくても、37 行以上で新色を追加できれば補間した。先頭 3 行で 148 色を入れた後に 149 色目を置くと、その行は新色を入れられない。行 13 なら追加なしが 11 行、行 14 なら 12 行になる。先頭を 147 色にすると、行 14 に 2 色を足したときに 148 色目は入れられるので、追加なしは 11 行に戻る。

手元の Windows x86、CP932、メモリ DC で幅ごとに 256 条件。新色だけを配置する列、色を再利用する列、後続行まで埋めてから行ごとに判定する列の各 16,640 条件で、出力 (1,0) の判定と一致し、各系列を 30 回確認した。左上 2×2 は黒・青・緑・赤を固定した。別倍率や任意の切り抜きはこの測定の範囲外。

高さ H が R ちょうどのときは、同じ手順で L を floor(W×R/8) に変える。空き行は許されない。たとえば 49×48 で全色が違うと、先頭 6 行で 294 色を使い切り、次の行で追加できず複製する。64×48 は R=37、L=148 なので、全色が違えば 3 行目に 148 色目を追加してから止まり、補間する。幅 32〜96、H=R の新色と繰り返しを含む 2 系列各 8,320 条件を手元で 30 回調べた。

補間に入った縦横 2 倍の 32 bpp では、色成分ごとに次の順で求めた値が一致した。

1. 元の範囲を超えた読み出しを最寄りの端に寄せる。元の上下 1 行ずつの外側まで、中心 c に `floor((4c−左−右−上−下)/8)` を足し、0〜255 に収める。左右の外側はこの処理の後の端の列を繰り返す。
2. 先の座標 i に対して元の座標は floor(i/2)。隣は偶数のとき一つ前、奇数のとき一つ後。中心 a と隣 b を `floor((3a+b+2)/4)` で混ぜる。縦で整数にしてから横を計算する。
3. 64×48 の乱数画像 32 枚で、横を先にすると 254,548 成分、最後だけ丸めると 272,044 成分が異なり、縦を先にすると差が無かった。幅 32〜96、H=R、R+10、R+20、R+30 の乱数画像 260 枚でも、複製か補間かを分けると全画素の RGB が一致した。いずれも手元の x86、CP932、メモリ DC で 30 回一致した。

### 16,384 画素を超える場合

縦横2倍の同じ条件で W×H が 16,384 を超えると、上の行数と L の規則から切り替わる。行 0、6、12、… の全体で同じ RGB の分類を使い、20 種類に達すると補間した。64×257・128×129・256×65 の全 451 行で、左上の 2×2 を黒・青・緑・赤とし、1 行の x=2 から 18 色を追加した。6 の倍数の行に置いたときだけ補間し、追加を 17 色に減らすとどの行でも複製した。128×128 では先頭の 153 色で補間し、128×129 では先頭の 20 色で補間した。

日本語 Windows x86、CP932、32 bpp のメモリ DC。境界の両側を含む 5,472 条件と、上限を広げた 2,112 条件で分岐が一致した。16,384 画素を超える乱数画像 68 枚でも、鮮鋭化と縦からの補間で全 RGB が一致した。各系列を 30 回確認した。

## HALFTONE の大きな元の拡大の掃引 (guest/halfsweep.golden、CI の Windows、2026-12-26)

幅 8〜768 の 12 通り、高さ、色の置き方 3 通り、倍率 (2,2)・(3,3)・(4,4)・(2,4)・(6,6)・(7,3)・(8,8)・(5,2) を擬似乱数で選び、全画素のハッシュを比べた。1,500 条件 (ゲストはその先頭の 200 条件) の全てが上の節の手順と一致した。複製か補間かの選び方は倍率によらず、16,384 画素を超える元は幅によらず 6 行おきの色の数で選ぶ。

## GetObjectA・W と旗の無いフォントの登録 (objectw.golden・fontpub.golden・fontpubmix.golden、CI の Windows、2026-12-25)

- 論理フォントの実体は ENUMLOGFONTEXDVW の 356 バイト。GetObjectW はそれを大きさの分まで (356 まで) 書き、書いた大きさを返す。出力先が NULL なら大きさによらず 92。CreateFontIndirectW と CreateFontIndirectExW は名前の欄を NUL の後ろまで覚える。DESIGNVECTOR は印を覚え、軸の数は 0。
- GetObjectA の大きさ 60 と 92 は名前を NUL まで書いて 60。188 は 4 つの名前を NUL まで (全体の名前の欄の最後のバイトも 0)、260 は DESIGNVECTOR の 8 バイトも書く。他は 260 まで LOGFONTA とその後ろを書く。出力先が NULL なら 60。
- 名前の NUL の後ろなどは、Windows では回ごとに違うスタックの残りになる範囲がある。sake は 0 にする。
- 消したフォントは、出力先が NULL なら LOGFONT の大きさ、他は 0。領域と DC は ERROR_INVALID_HANDLE。GDI のオブジェクトでない値は最後のエラーを変えずに 0。
- 色空間は、足りる大きさなら A も LOGCOLORSPACEA を書くが 0 を返す。ペンに大きさ 0 の出力先を渡すと ERROR_NOACCESS。
- 旗の無い登録は、NULL の名前は 0 で最後のエラーを変えず、空の名前は ERROR_INVALID_PARAMETER。プロセスで初めて成功した旗の無い登録だけ、最後のエラーが ERROR_INSUFFICIENT_BUFFER (他は ERROR_FILE_NOT_FOUND)。外すのは旗の同じ登録だけ。

## メタファイル (guest/gdimeta.golden)

- WMF の見出しは 9 語 (mtType 1、ファイルへ書いても 1)、記録は 5 語 (座標は下の 16 ビット)。EMF の見出しは 108 バイトで、説明は 4 バイトの境まで埋める。EMF に残る呼び出しは MoveToEx (27) と LineTo (54)。
- EMF の外接の四角は線の端の点を含む。線の無い記録は (0, 0, -1, -1)。枠は四角を装置の mm と画素の比で 0.01 mm へ直したもの (四捨五入、半分は 0 から遠い方)。
- CreateEnhMetaFile の説明は、初めて NUL が 2 つ続く所まで読む。逆向きの枠は ERROR_INVALID_PARAMETER で NULL (幅 0 は通る)。
- WMF の DC は前の位置を書かず、GetCurrentPositionEx は ERROR_INVALID_PARAMETER。
- DeleteObject はメタファイルの DC と EMF に FALSE を返して残すが、WMF は FALSE を返して消す。
- GetEnhMetaFileHeader は 88 未満の入れ物に ERROR_INSUFFICIENT_BUFFER、他は 88・100・108 のうち入る最も大きい長さを写し、nSize をその長さにする。
- sake が断るもの: 1024x768 でない画面の EMF、画面とウィンドウの DC の他の参照の DC、描く先の DC を受け取る関数にメタファイルの DC を渡すこと、装置かパイプの名前 (NUL の WMF は作れて CloseMetaFile が ERROR_INVALID_BLOCK の NULL)、他が読む共有で開いているファイルへの WMF (作れて 0 バイトになる。そのときの GDI の共有は測っていない)、ファイルを持つ WMF の DeleteObject。

### ファイルへ書くメタファイル (guest/gdimetafile.golden)

- 作るとファイルができる (属性 32)。前からあれば中身を捨て、最後のエラーは ERROR_ALREADY_EXISTS。新しければ 0。
- 記録の間は共有なし: 読み・書き・削除は ERROR_SHARING_VIOLATION。属性を聞くだけの開き方はできる。
- 閉じると中身はメモリのメタファイルと同じバイト列。メタファイルがある間は、読む共有の読み取りだけができ (読む共有の無い開き方、書き込み、削除は 32)、DeleteMetaFile・DeleteEnhMetaFile の後は全てできる。ファイルは残る。
- 他が開いているファイル: 共有なしで持たれていれば両方とも NULL で 32。読み書きの共有で持たれていれば EMF は 32。
- 読み取り専用・隠し・システムのファイルは NULL で 5。無いディレクトリは 3、ディレクトリは 5、使えない字の名前は 123。
- EMF の DC の DeleteDC は TRUE で、その後の GetObjectType と CloseEnhMetaFile は ERROR_INVALID_HANDLE。ファイルを書く DC なら、ファイルは開いたまま残る。WMF の DC の DeleteDC は FALSE で DC が残る。

## 欧文の書体の字の三つの幅 (guest/abcwest.golden、CI の Windows、2026-12-27)

- Verdana と Segoe UI の通常の太さ (em が 8 から 24 と 32 画素、ASCII) の GetCharABCWidthsW は、字の命令を実行した輪郭の列。白黒の DC は白黒の実行で全部一致し、色の深い DC は ClearType の実行で一致する (sake が合わない 31 字は断る)。
- 点の無いグリフは命令を実行せず [a, 1, c]。列の幅が無くなる細い字も幅は 1。

## FloodFill・ExtFloodFill (guest/floodfill.golden、CI の Windows、2026-12-31)

- 成否にかかわらず最後のエラーは変えない。NULL とブラシのハンドルを DC に渡すと 0 を返して ERROR_INVALID_HANDLE。
- 塗る範囲は始めの点から上下左右につながる画素。FLOODFILLBORDER は境の色でない画素、FLOODFILLSURFACE は渡した色の画素。始めの点がその条件に合わなければ 0。
- 色は面の形式へ直した値が一致するかで比べる (24・32 ビットは 1 違えば不一致)。16 と 8 ビットは近い色へ丸めてから比べる。
- 塗りは DC の ROP2 と、ブラシの原点と、網かけの透明の背景に従う。
- 中空のブラシの DC と、ビットマップを選んでいないメモリの DC は、どの点・色・種類でも TRUE で何も変えない。
- clip の外へは広がらない。始めの点が clip か面の外なら 0。始めの点は座標の写しを通る。
- 0 と 1 でない種類は、始めの画素を色によらず塗り、そこから渡した色の画素へ広がる。

## 網かけのブラシの透明の背景と領域の塗り (guest/hatchmode.golden、CI の Windows、2026-12-31)

- 透明の背景では、図形の中の塗り (Rectangle・RoundRect・Ellipse・Polygon・Pie・FillPath) と領域の塗り (FillRgn・PaintRgn・FrameRgn) は網かけの線の間を残す。PatBlt と FillRect は背景の色で塗る。
- 領域の塗りは DC の ROP2 に従う。FillRect は従わない。

## PolyDraw (guest/polydraw.golden、CI の Windows、2026-12-31)

- 種類は PT_MOVETO・PT_LINETO・PT_BEZIERTO で、後の二つは PT_CLOSEFIGURE を付けてよい。ベジエは 3 点ずつで、閉じる印は三つ目だけ。
- 使えない値か並びがあれば FALSE で、位置も最後のエラーも変わらない。面へは何も描かず、パスにはその手前までが残る。
- 破線は PT_MOVETO で数え直し、閉じた後は続ける。
- 閉じて終えた後、GetCurrentPositionEx と 1 画素の実線の LineTo は最後の点を使い、他の線とパスは閉じた輪郭の始まりから引く。写像を変えた後は、ArcTo 以外は最後の点を使う。ArcTo は測れていないので断る。
- 不透明の背景の破線は、同じ描画で灯った画素を、後の消える画素が塗らない。

## LineDDA (guest/linedda.golden、CI の Windows、2026-12-31)

- 主な方向に 1 ずつ進み、従う方向はちょうど半分なら始点の側に丸める。どの向きでも同じで、終点は渡さない。
- 呼び戻しが NULL なら FALSE、他は TRUE。最後のエラーは変えない。

## EnumObjects (guest/enumobj.golden、CI の Windows、2026-12-31)

- 画面の DC、メモリの DC、1・4・8・16・24・32 ビットの DIB、32 ビットの DDB のどれでも同じ列を渡す。
- ペンは 100 個 (線の種類 0 から 4 ごとに 20 色、幅は 0)。ブラシは 140 個 (単色 20 色の後、網掛け 0 から 5 ごとに 20 色)。
- 呼び戻しが 0 を返せば止めて 0、全部渡せば最後の答え。
- 種類が 1 と 2 の他は ERROR_INVALID_PARAMETER で 0 (DC より先に見る)。DC でないハンドルは最後のエラーを変えずに 0。
- NULL の呼び戻しは測っていないので断る。

## meta 領域 (guest/metargn.golden、CI の Windows、2026-12-31)

- 描く所、`GetClipBox`、`PtVisible` は meta 領域と clip の両方の中。`GetClipRgn`・`OffsetClipRgn` は meta を見ない。
- `GetRandomRgn` の 1 は clip、2 は meta、3 はその重なり、4 はメモリ DC の面の全体。領域は装置の座標。無ければ 0、0・5・0x101 も 0。NULL の DC か領域は -1。最後のエラーは変えない。
- `SetMetaRgn` は重なりを meta にして clip を外す。戻り値は新しい meta の複雑さで、面の外の所も数える。どちらも無ければ `SIMPLEREGION`。DC でないハンドルは 0 と ERROR_INVALID_HANDLE。
- meta があるときの `SelectClipRgn`・`ExtSelectClipRgn` の戻り値は、meta と clip と面の重なりの複雑さ。NULL を選ぶと `SIMPLEREGION`。
- `SaveDC`・`RestoreDC` は meta も戻す。

## DC の小さな関数 (guest/smalldc.golden、CI の Windows、2026-12-31)

メモリ DC と画面の DC は同じ答え。

- `FixBrushOrgEx` は 0 で、何も書かず、最後のエラーも変えない。
- `SetMapperFlags` は 0 と 1 だけを受けて前の値を返す。他の値と DC でないハンドルは GDI_ERROR と ERROR_INVALID_PARAMETER。`SaveDC` で戻る。
- `GetAspectRatioFilterEx` は旗が 1 なら (96, 96)、0 なら (0, 0)。
- `CancelDC` は DC なら 1、他は 0 と ERROR_INVALID_HANDLE。`UpdateColors` は 0。
- DC でないハンドルの `SaveDC`・`RestoreDC` は 0 と ERROR_INVALID_HANDLE、`SetBrushOrgEx` も同じ。`GetBrushOrgEx` は 0 と ERROR_INVALID_PARAMETER。
- `SetColorAdjustment` が受ける値 (全部の欄の全部の値を一度試した。Actions の run 52990978179。境目は golden にある): 大きさは 24 だけ、旗はどの値も受けて下 2 ビットを覚える、光源は 0 から 8、ガンマは 1344 から 65000、黒は 4000 まで、白は 6000 から 10000、残りの 4 つは -100 から 100。外れは 0 で最後のエラーを変えない。DC でないハンドルは ERROR_INVALID_HANDLE。

## 拡大する写像のペン (guest/penmap.golden、CI の Windows、2026-12-31)

- GM_COMPATIBLE で縦横同じ整数倍に拡大する写像では、CreatePen の太さ 1 以上のペンの図形は、装置の点を写像なしで「太さ × 倍率」のペンで引いた図形と画素が同じ (折れ線、矩形、楕円、角丸、ベジエ、弧、線の形 0 から 6)。太さ 0 は 1 画素のまま。
## 伸縮する写像の太いペン (guest/scalepen.golden・scaledraw.golden、CI の Windows、2027-01-01)

- GM_COMPATIBLE で世界の変換の無い写像の CreatePen の太さ 1 以上のペンと、丸い端と継ぎの実線の幾何のペンは、装置の上の直径 (1/16 画素) を「太さ × 16 × |ビューポートの伸幅 / 窓の伸幅|」の最も近い整数にして、横と縦で別に決める。
- 縦横が同じで 6.25 画素 (100) までなら、画素に丸めた太さのペン。6.5 画素 (104) からは半径が直径の半分の円を折れ線にした形 (整数の画素なら同じ太さのペン)。縦横が違えば、大きさによらず半径が直径の半分の切り上げの楕円を折れ線にした形。
- 装置の太さが 1 画素の CreatePen の実線は、太らせた形でなく画素の線を引く。WidenPath は太らせた形を返す。幾何のペンは 1 画素でも太らせて塗る。
- 直径の丸めがちょうど真ん中で先の形が変わる大きさ、6.25 画素と 6.5 画素の間の円、四角と平らな端、尖りと面取りの継ぎ、1 画素の CreatePen の破線は測っていないので断る。

## 整数倍でない写像の図形 (guest/scaleshape.golden、CI の Windows、2027-01-01)

- GM_COMPATIBLE で世界の変換の無い写像の、ペン無しか太さ 0 の `Rectangle`・`Ellipse`・`Polygon` は、箱の角と点を `LPtoDP` と同じに丸めて写し、その装置の点を写像なしで引いた絵と画素が同じ。`LPtoDP` を呼んだ後も丸め方は変わらない。
- 太いペンの図形は、装置の点と「伸縮する写像の太いペン」の先で引く。
- 楕円の先の矩形の枠、太い PS_INSIDEFRAME の矩形、ペン無しの `RoundRect` の角の丸め方は、写した角で引いた絵と合わないので断る。

## DrawText の字の組の詰め (guest/kernpair.golden・kernmore.golden・segwidth の一覧、CI の Windows、2027-01-01)

- DrawText (DT_CALCRECT と描画) は、Segoe UI と Verdana で、字の組に GPOS の kern の特徴の値を足す。GetTextExtentPoint32 と TextOut は足さない。list view の LVM_GETITEMRECT の文字の矩形は詰めた幅、LVM_GETSTRINGWIDTH は詰めない幅。
- 足す画素は一組ごとの `値 × em の画素 ÷ unitsPerEm` を一番近い整数にしたもので、半分は大きい方 (ScriptPlace と同じ)。Segoe UI の 12 と 24 画素の ASCII の全ての組で一致。
- & の印をまたいで詰める。SetTextCharacterExtra の値は、詰める書体の DrawText の長方形に入らない (sake は文字の間隔のある機械のフォントを今までどおり断る)。
- Tahoma・Microsoft Sans Serif・MS Shell Dlg・Courier New は詰めない。Arial・Times New Roman・Calibri は詰める (sake の機械に無い)。
- 太字・斜体の詰めは測っていない (sake の太字と斜体は詰めない)。部品の中の文字の描画 (list view の欄など) の詰めも測っていない。

## 太さと斜体で選ぶ書体 (guest/facepick.golden・faceweight.golden、CI の Windows、2027-01-02)

- 斜体の面のある家族は、lfItalic で斜体の面を選び、tmItalic は 0xFF。
- 普通と太字の面のある家族の境目: Segoe UI と Verdana の直立は太さ 550 まで普通の面、551 から 611 は普通の面の太字の合成、612 から太字の面。斜体は 549 まで斜体、550 は太字の斜体、551 から 608 は合成、609 から太字の斜体。Yu Gothic は 549 まで普通、550 は太字の面、551 から 608 は合成、609 から太字の面。
- 面の太さが一つの家族は、面の太さより 150 を超えて重く頼むと太字を合成する (Light は 451、Semilight は 501、Semibold は 751 から。Black は合成しない)。
- DrawText の字の組の詰めは、Segoe UI (Light・Semilight・Semibold・Black も) と Verdana の、太字 (面と合成) と斜体でもある。

## 印刷機でない DC への印刷の関数 (guest/printdc.golden、CI の Windows、2027-01-01)

メモリ DC と画面の DC は同じ答え。「DC でない」は NULL とブラシのハンドル。

- `StartDocA` と `SetAbortProc` は -1 で最後のエラーを変えない。DC でないハンドルは ERROR_INVALID_HANDLE。
- `StartPage`・`EndPage`・`EndDoc`・`AbortDoc` は DC でも DC でなくても -1 と ERROR_INVALID_HANDLE。
- `Escape(QUERYESCSUPPORT)` が DC に 1 を返すのは 0..0xFFFF のうち 0x100 と 0xC01 だけ。DC でないハンドルには 8・0x100・0xC01 が 1。最後のエラーは変えない。
- `Escape` の他の番号は DC に 0 (入力が NULL の 0..4200 を全部試した)。入力が NULL の 5 と 8 だけは -1 と ERROR_INVALID_PARAMETER。DC でないハンドルは 0 と ERROR_INVALID_HANDLE。
- `ExtEscape` は DC に 0 で最後のエラーを変えず、出力の指定した長さを 0 で埋める。DC でないハンドルは 0 と ERROR_INVALID_HANDLE で出力に触らない。
- `GdiComment` はどのハンドルにも 1。
- `SetDeviceGammaRamp` に今の表 (i*257) を渡すと DC には 1 で最後のエラーを 0 にする。NULL の DC は 0 で何も変えない。ブラシは 0 で最後のエラーを 0 にする。NULL の表は ERROR_INVALID_PARAMETER。
- `ColorMatchToTarget` は DC にもブラシにも 0 とエラー 2018、NULL の DC は ERROR_INVALID_PARAMETER (ICM を切った状態)。
- `ResetDCA(dc, NULL)` は 0。DC には最後のエラーを変えず、DC でないハンドルは ERROR_INVALID_HANDLE。

## WMF の再生 (guest/playstate.golden・guest/playdraw.golden、CI の Windows、2027-01-01)

`SetMetaFileBitsEx`:

- 18 バイトより短いバイト列と、種類が 1 と 2 のほか、見出しが 9 語でない、版が 0x100 と 0x300 のほかは NULL と ERROR_INVALID_DATA。
- 終わりのレコードまで無ければ NULL で、最後のエラーは変えない。終わりより後ろのバイトは持たない。
- 見出しの大きさの欄は、持つ長さの半分にする。種類 2 は 1 にする。最初のレコードの長さが壊れたバイト列は、渡した全部を持つ。

`PlayMetaFile`:

- 戻り値は TRUE。閉じた WMF でないハンドルは FALSE と ERROR_INVALID_HANDLE、DC でないハンドルは FALSE で最後のエラーを変えない。最初のレコードの長さが壊れた WMF は何もせず FALSE。
- 定めの無い番号のレコード、無い番号の選択と削除、表に空きの無いオブジェクトの作成、戻す先の無い `RestoreDC` は何もせずに続ける。
- 再生の前に積んだ状態を戻した後は、次のレコードを行わず FALSE。そのレコードが終わりなら TRUE。
- 再生の後は、始めに選んでいたペンとブラシに戻る。写像、色、ROP2、背景の形などはレコードが置いたまま残り、`SaveDC` は積んだまま残る。

## 太い PS_INSIDEFRAME の丸い図形 (guest/insideell・insideround・insidepie・insidechord・insidearc.golden、CI の Windows、2026-12-31)
- Ellipse・RoundRect・Pie・Chord・Arc の中心線の両端は、画素の箱 [l,r)×[t,b) の端から装置のペンの直径の半分だけ内 (28.4 で 16l+8w … 16r-8w)。塗り方は実線の幾何ペンと同じ。角の丸さと弧の端の角度は元の矩形のまま。
- 伸縮する写像では、直径は画素に丸める前の値 (太さ 3 を 3/2 倍にすると 4.5 画素)。先の画素の形は丸めた太さのまま。
- 箱がペンより小さいと、Windows はペンより細い形を描く (8 の太さで幅 7 の箱は幅 6 画素、2 の太さで 1×30 の箱は 1 画素)。形の規則は分かっていないので sake は断る (`InsideFrameShape`)。
- 直径が縦横で違う写像 (横と縦の倍率が違う) と、直径が 1/16 画素の奇数になる写像では、半分だけ寄せた形が実機と合わないので断る (`InsideFrameShape`)。
- ArcTo と AngleArc は、現在の位置を測っていないので断る。

## バイト列の拡張メタファイル (guest/emfbytes.golden、CI の Windows、2027-01-02)
- SetEnhMetaFileBits は、見出しの言う長さ (nBytes) が渡した長さ以下なら先頭 nBytes を持つ。足りなければ ERROR_INVALID_DATA。種類か署名が違えば 0 で、最後のエラーは変えない。NULL の番地は例外になる。
- GetEnhMetaFileDescriptionW は終わりの NUL を足さずに入るだけ写す。A は入れ物が 0 なら全部の長さ、短ければ入るだけ書いて ERROR_INSUFFICIENT_BUFFER で GDI_ERROR。
- GetEnhMetaFilePaletteEntries は終わりの記録の色を写す。メタファイルでないハンドルや別の形のハンドルには ERROR_INVALID_HANDLE (説明とパレットは GDI_ERROR、写しは 0)。

## GetCharacterPlacementW (guest/charplace.golden、CI の Windows、2027-01-02)
- GCP_RESULTSW を渡すと、送り幅と戻り値の幅は DrawText と同じ字の組の詰めを含む。NULL なら GetTextExtentPoint32W と同じで詰めない。
- GCP_REORDER・GCP_USEKERNING・GCP_GLYPHSHAPE は、左から右の ASCII の結果を変えない。lpClass は 1、lpOrder は順のまま、lpCaretPos は字の始まり。
- GCP_MAXEXTENT は幅に収まる字だけを書き、nMaxFit にその数を入れる (nGlyphs は字の数のまま)。収まる分は詰め直す。収まらない字の lpCaretPos は 0 にし、ほかの欄は変えない。
- 字の数が 0 なら ERROR_INVALID_PARAMETER で 0 を返し、何も書かない。

## GetICMProfileA・GetICMProfileW (`guest/icmprof.c`)

- 画面・窓・メモリ・拡張メタファイルの DC はどれも `C:\Windows\system32\spool\drivers\color\sRGB Color Space Profile.icm` を返す。色空間を替えても、色の管理を ON にしても同じ。
- 大きさは終わりの 0 を含む文字数 (69)。入れ物が NULL か足りなければ要る大きさを書いて FALSE と ERROR_INSUFFICIENT_BUFFER。
- 消した DC、DC でないハンドル、古いメタファイルの DC は何も書かず FALSE と ERROR_INVALID_PARAMETER。
- W 版に NULL の入れ物で足りる大きさを告げると Windows は書き込みで落ちる (sake は名前を付けて止まる)。

## GM_ADVANCED の図形 (`guest/gmadv.c`)

平行移動だけの写像の GM_ADVANCED の DC では、次のようになる。

- Rectangle・RoundRect・Ellipse・Pie・Chord・Arc は右と下の縁まで描く (GM_COMPATIBLE で右と下を 1 広げた箱と同じ画素。弧の形はパスで描いたものと同じ)。
- ペンが NULL の丸い図形は、同じ図形のパスの FillPath と同じ画素。
- 太い PS_INSIDEFRAME の図形は GM_COMPATIBLE と同じ箱。FillRect・FrameRect・InvertRect・PaintRgn・DrawFocusRect・PatBlt・Polygon・線も変わらない。
- 幅か高さが 0 の箱は 1 画素の幅で線になる。
- PaintRgn と FillRgn は、中空のブラシなら空でない領域に何も塗らず FALSE (GM_COMPATIBLE も同じ)。
- FrameRect は高さが 2 に満たないと左右の辺を上の一つ下と下の一つ上の間に塗る (高さ 0 なら 2 行)。

## 世界の変換で伸ばすか端数をずらした GM_ADVANCED の線と図形 (guest/gmworld.golden・guest/gmtie.golden)

回転も傾けも無い世界の変換の下で、PS_NULL か 1 画素の化粧ペンで描くとき。

- `Ellipse`・`RoundRect`・`Polygon`・`Polyline`・`PatBlt` は、点を 28.4 のまま写して同じ形のパスを描くのと同じ画素。
- `Rectangle` は、対角の二点を 28.4 へ写して画素へ切り上げた角を、右と下の縁まで含む箱にする。
- `LineTo` は、世界の変換が平行移動だけなら両端の 28.4 の座標を画素へ切り捨てる (ずらし 0.25・0.5・0.75・0.3125/0.6875・負の値)。
  伸縮があれば 28.4 のまま引き、`StrokePath` と同じ画素。

