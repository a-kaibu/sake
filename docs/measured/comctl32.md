# comctl32 の実機の測定

## ImageList_Read (guest/imagelist.golden、CI の Windows と 808、2026-12-21、体験版 9ecf)

- 流れは IStream の Read だけで順に読む。初めは 28 バイトの見出し: 目印 0x4C49・版 0x0101・画像の数・持てる数・増やす数・幅・高さ (各 16 ビット)・背景 (32 ビット)・印 (16 ビット)・重ねる画像の番号。目印か版が違えば、見出しだけを読んで NULL (最後のエラーは変えない)。
- 続く帯は BITMAPFILEHEADER・BITMAPINFOHEADER・色表・画素。画素は 4096 バイトに入る行の数ごとに読む。印 0x10FF (Delphi) は色の帯・1 ビットのマスクの帯・終わりの 22 バイト、0x21 (ILC_COLOR32 | ILC_MASK) は色とマスク、0x20 は色だけ。32 ビットの DIB セクションの帯は、画素をセクションのメモリへ一度に読む。
- 読みが足りないか見出しの大きさが違えば、作った帯を消して NULL。プロセスで最初に作れた並びは最後のエラーを 0 にし、次からは変えない。
- 帯は横に 4 枚ずつ並ぶ。印 0x10FF の色の帯は画面と互換のビットマップ (GetObjectA で 32 ビット)、マスクは白黒のビットマップになる。
- ImageList_GetImageInfo は IMAGEINFO の Unused1・Unused2 に触れない。番号が数の外なら何も書かずに FALSE。
- NULL の並び: ImageList_GetIconSize・ImageList_Destroy は FALSE、ImageList_GetImageCount・ImageList_GetBkColor は 0 で、最後のエラーは変えない。

## _TrackMouseEvent (guest/trackcc.golden、808、2026-12-22)

- user32 の TrackMouseEvent と同じ筋書き (guest/track.c) の出力が一字も違わない。返り値・最後のエラー・WM_MOUSELEAVE の届き方のどれも同じで、sake は user32 の同じ関数へ渡す。

## プロパティシートのページ (guest/proppage.h、808 の comctl32 5.82、2026-12-22)

- CreatePropertySheetPage は dwSize 40 から 4096 の構造体を受け取り、下の 19 ビット以外の旗があれば 0。どちらの失敗も最後のエラーは変えない。
- ハンドルは、呼び返しに渡す写しの 8 バイト前。写しは dwSize の終わりまで (先の欄の外の利用者のデータも) 同じ中身で、旗で使う文字列だけが写しに替わる。0xFFFF 以下の値と NULL はそのまま。PSP_DLGINDIRECT が無ければ pszTemplate も文字列として写す。
- 終わりに A も W も付かない CreatePropertySheetPage は A とも W とも番地が違い、働きは A と同じ (guest/proppagen.c)。
- PSPCB_ADDREF は dwSize が 40 (初めの版) のページには来ない。PSPCB_RELEASE は来る。呼び返しの答えは使わない。親の数は ADDREF の前に増え、RELEASE の後に減る。
- A と W の違い: W の写しの旗は 0x3FFF で切れる。W は壊すときに写しの今の旗・呼び返し・親の数の番地を読み、RELEASE の中の書き換えにも従う。A は写しを書き換えても作ったときの値で動く。
- 見出しの旗 (PSP_USEHEADERTITLE・PSP_USEHEADERSUBTITLE) を、その欄の入らない大きさで立てると、実機は範囲の外を読み、答えは前の呼び出し次第で、落ちることもある (comctl32.dll の 0x5C38 か 0x8750)。DestroyPropertySheetPage(NULL) は落ちる (0x884C)。sake はどれも止める。

## 作る間の平らなスクロールバー (guest/qliebars・qlieform.golden、808、2026-12-22、体験版 b502)

- WM_NCCREATE の間に FlatSB_SetScrollInfo を呼ぶフォームでも、答えと GetScrollInfo の値は作った後と同じ。題名の欄のアイコンの尋ね (WM_GETICON) もその中で済み、後の列ではもう尋ねない。
- FlatSB_GetScrollPos は user32 の GetScrollPos と同じ。

## 平らなスクロールバー (guest/flatsb.golden、808、2026-12-21、体験版 b502)

コモンコントロール版 6 の manifest を持つ実行ファイルで、隠れた太い枠のフォーム (様式 0x06CA0000) に対して。

- InitializeFlatSB は 1 を返す (NULL のウィンドウでも、二度目でも)。最後のエラーも様式も変えず、メッセージも送らない。
- FlatSB_SetScrollProp は InitializeFlatSB の前も後も、どの番号でも 0。最後のエラーを変えない。
- FlatSB_SetScrollInfo (fMask 0x17、最小と最大 0) は user32 の SetScrollInfo と同じ答えになる: 0 を返し、様式も客領域も変えない。
  - スクロールバーの情報の無いウィンドウでは、縦なら情報を作って最後のエラーを 0 にする。GetScrollInfo はその棒に範囲 0..0・ページ 1 (渡したページが 0 なら 0)、もう一方に既定の範囲 0..100・ページ 0 を答える。
  - 情報が在るときに、もう一方の棒へ同じ空の範囲を置くと、情報ごと無くなり最後のエラーは ERROR_NO_SCROLLBARS (0x5A7)。同じ棒へもう一度なら残って 0。
- 初めの FlatSB_SetScrollInfo は WM_GETICON (2・0・1) を一度だけ送る (題名の欄のアイコンの一度の尋ね)。
- 版 6 の comctl32 は 5.82 に無い TaskDialogIndirect なども export する。sake は 5.82 の一覧だけを持つので、版 6 を求める実行ファイルが一覧に無い名前を尋ねたら、無いとは答えずに止める。

## 引き継いだタブ (guest/qlieconf.golden、808、2026-12-22、体験版 b502)

comctl32 5.82 の SysTabControl32 を引き継いだ、隠れた親の中のウィンドウに対して。

- WM_CREATE は、親へ WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE、自分へ同じ様式の WM_STYLECHANGING と WM_STYLECHANGED を送って 0。最後のエラーは WM_QUERYUISTATE の前に 0、WM_STYLECHANGED の前に ERROR_INVALID_HANDLE、終わりに 0。
- 最初に足した見出しが選ばれる。TCM_SETCURSEL は前の選びを返し、範囲の外なら -1 で選びを変えない。
- TCM_GETITEM は、文字を渡した長さに切って終わりの 0 を足し、状態の欄を 0 にする。
- TCM_ADJUSTRECT は、左右と下を 4、上を tmHeight + 9 だけ縮める。

## 版 5.82 の平らなスクロールバー (guest/flatform.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 版 6 の manifest が無い実行ファイルの InitializeFlatSB は、ウィンドウの手続きを差し替えて TRUE を返す。無いウィンドウは
  ERROR_INVALID_WINDOW_HANDLE で 0。
- FlatSB_SetScrollProp は、様式と背景の色の四つの番号で、差し替えたウィンドウなら TRUE、他は 0。
- 差し替えた手続きは、どのメッセージも元の手続きへ渡す。FlatSB_SetScrollProp か FlatSB_SetScrollInfo を呼んだ後の WM_NCCALCSIZE は、
  続けて wParam 0 でもう一度渡し、戻った長方形をクライアントにする。
- 子のスクロールバーは、両方の範囲が空になっても入れ物を無くさず、もう片方を 0 から 100 に戻す。
