# uxtheme の Windows 実機の測り (808、Windows 10.0.26300)

## export の名前 (guest/exportsux.golden)

- uxtheme.dll は functions=0xC7、names=0x55 (85 個)。guest/exports.golden と別の時 (Windows の版が上がった後) に測ったので別の golden に置き、build.rs が二つを一つの表にする。

## テーマの有無 (guest/uxtheme.golden・guest/uxthemev6.golden、2026-12-21、体験版 c02c)

- LoadLibraryA("uxtheme.dll") は読み込む前に無い DLL を読み込み、最後のエラーを 0 にする。
- IsAppThemed はプロセスで最初の呼び出しが FALSE、二度目からは TRUE。IsThemeActive は TRUE、GetThemeAppProperties は 3 (STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS)。どれも最後のエラーを 0 にする (呼ぶ前の 1234 を消す)。
- Common-Controls 6 の manifest (guest/uxthemev6.rc) の有無で答えは変わらない (二つの出力は名前の他は同じ)。
- どちらも 3 回とも同じ (sha256 563DB793… 497 バイト、8C85DEE3… 501 バイト)。
- IsAppThemed より前に他の関数を呼んだときの最初の IsAppThemed は測っていない (UxthemeCase::FirstAppThemedAfterOthers)。

## ボタンのクラスの絵 (guest/themebtn.ja-golden、2026-12-22、日本語版 Windows 808、体験版 c02c)

- OpenThemeData(L"Button") は開くたびに同じハンドルを返し、最後のエラーを 0 にする。無いクラスは NULL で、最後のエラーは 0x80070490 (ERROR_NOT_FOUND の HRESULT)。
- CloseThemeData は、最後の一回も S_OK で、最後のエラーを変えない。
- DrawThemeBackground の丸いボタン (部品 2) とチェックの箱 (部品 3) の 96 dpi の絵は 13 × 13 で、画素ごとの透け具合を持つ。32 ビットの DIB の空いたバイトには透け具合を重ねた値が残る。絵は宿主の表 (crates/sake/src/win/uxtheme/button) に置く。

## 描画のバッファ (guest/bufpaint.golden・guest/bufwindow.golden、808、2026-12-22)

- BufferedPaintInit を呼ぶ前でも BeginBufferedPaint は働く。二つは呼んだ数を数え、数の無い BufferedPaintUnInit は E_FAIL。
- BeginBufferedPaint は、書く先の DC が NULL なら最後のエラーを変えずに 0。他はどれも最後のエラーを 0 にする。BP_PAINTPARAMS の大きさが 16 でないか、形が 0 から 3 の外か、写す先か四角が NULL か、四角が空か逆か、除く四角が空なら、NULL の DC を書いて 0。写す先からはみ出す四角はよい。
- 形 0・1・2 は 32 ビットの DIB (0 と 1 は下の行から、2 は上の行から)、3 は白黒で、幅を 32 の倍数へ切り上げ、色表は黒と白。DC は文字の色が黒、背景が白、背景の様式が透過で、原点は四角の左上。
- GetBufferedPaintBits は形 0 だけ NULL と 0 を書いて E_FAIL。NULL のポインタはハンドルより先に調べ、最後のエラーを変えずに E_POINTER。
- NULL のハンドルは 0 か E_FAIL で最後のエラーは 0。EndBufferedPaint(NULL) だけは最後のエラーを変えずに E_INVALIDARG。
- BufferedPaintClear と BufferedPaintSetAlpha は、逆の四角の E_INVALIDARG を、形の E_FAIL より先に答える。外れた四角は S_OK。白黒と形 0 の BufferedPaintSetAlpha は E_FAIL。
- EndBufferedPaint は除く四角の外だけを BitBlt (BLENDFUNCTION があれば AlphaBlend) で写す。
