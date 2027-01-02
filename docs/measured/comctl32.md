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

## PropertySheetW (guest/sheetwide.golden、CI の Windows、2026-12-27)

ページが二つのシートを切り替えて OK で閉じる流れは、ANSI のシート (guest/sheettabs.golden の two) と呼び返し・通知・窓の並びが同じ。違いは次のとおり。

- IsWindowUnicode は、枠のダイアログ・ページ・タブ・OK のボタンのどれも 1。枠もページも W のダイアログで作る。
- A の関数で手続きを差し替えた窓は IsWindowUnicode が 0 になる (初めの記録で枠と OK が 0 に見えた理由)。
- PSH と PSP の文字列 (題名とタブの見出し) は UTF-16。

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

## UninitializeFlatSB (guest/flatuninit・flatuninit6 の golden、CI の Windows、2026-12-27)

- 版 6 は、NULL でも、初期化の前でも後でも、アプリが手続きを差し替えた後でも S_OK で、何もしない。
- 版 5.82 は、スクロールバーの様式の無いウィンドウでは S_FALSE を返し、差し替えた手続きを戻す。アプリがその上に手続きを差し替えていれば手続きは残し、次の InitializeFlatSB はもう差し替えない。最後のエラーは変えない。
- 版 5.82 のスクロールバーの様式のあるウィンドウは、InitializeFlatSB が SetWindowPos (NOSIZE・NOMOVE・NOZORDER・NOACTIVATE・FRAMECHANGED) で枠を計算し直し、手続きは WM_NCCALCSIZE の間その様式を外して渡して、戻して wParam 0 でもう一度渡す。UninitializeFlatSB は手続きを戻して同じ SetWindowPos を送り S_OK を返す。sake はこの形のウィンドウの InitializeFlatSB を拒む。
- 版 5.82 の性質か範囲を置いた後の UninitializeFlatSB は、内部の様式を足して計算し直すことがある。sake は拒む。

## 版 5.82 の平らなスクロールバー (guest/flatform.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 版 6 の manifest が無い実行ファイルの InitializeFlatSB は、ウィンドウの手続きを差し替えて TRUE を返す。無いウィンドウは
  ERROR_INVALID_WINDOW_HANDLE で 0。
- FlatSB_SetScrollProp は、様式と背景の色の四つの番号で、差し替えたウィンドウなら TRUE、他は 0。
- 差し替えた手続きは、どのメッセージも元の手続きへ渡す。FlatSB_SetScrollProp か FlatSB_SetScrollInfo を呼んだ後の WM_NCCALCSIZE は、
  続けて wParam 0 でもう一度渡し、戻った長方形をクライアントにする。
- 子のスクロールバーは、両方の範囲が空になっても入れ物を無くさず、もう片方を 0 から 100 に戻す。

## 画像の並びを作る・足す・消す (guest/imageops.golden・guest/imageextra.golden、808 の comctl32 5.82、2026-12-22)

- ImageList_Create は最後のエラーを変えない。始めの数の負は 0、増やす数は 4 より小さければ 4、他は 4 の倍数へ切り上げる。帯は持てる数より 1 枚多い枠を、横に 4 枚ずつ並べる。
- 足りなければ、持てる数を「増やす数と足す数の大きい方 + 1」だけ増やす。ImageList_Remove は持てる数を減らさない。
- 帯の画素の形は ILC_* の色の印で決まる: 印なしと 4 は VGA の 16 色、8 は中間調のパレットの 256 色、0x10 は 5・5・5、0x18 は 24 ビット、0x20 は 32 ビットの DIB セクション、0xFE は画面と同じ装置のビットマップ。
- DIB セクションの並びへ初めて足すと最後のエラーは ERROR_INVALID_HANDLE。装置のビットマップの並びでは変わらない。
- マスクが白い画素は 0 (背景の色があればその色) になる。上の 8 ビットは画像のまま残る。
- 実の背景の色を決めると、帯の左上の画素に色を置いて戻すので、その画素の上の 8 ビットが 0 になる。
- ImageList_SetIconSize は画像を全て捨てる。0 の大きさでも TRUE、負なら ERROR_INVALID_PARAMETER で TRUE。

## 画像の並びを混ぜて描く (guest/imagemix・imageveil・imageramp・imagestale・imagework の golden、808、2026-12-22)

- 24・32 ビットの帯の ILD_BLEND25・ILD_BLEND50 は、枠の中で横と縦の和が偶数の画素を前の色にする。割合は効かない。
- 16 ビット以下の帯は全ての画素を混ぜる。ILD_BLEND50 だけなら半分ずつ、ILD_BLEND25 があれば画像が 3 で前の色が 1。16 ビットの半分ずつは、5 ビットの成分を先に半分 (切り捨て) にしてから足す。
- 16 ビットの帯では、混ぜた画像が終わりの画像の次の枠に残る。画像の枠かその枠から始まる描く大きさの矩形が帯に入らなければ混ぜない。
- 色表のある帯は色表を混ぜる。並びは混ぜた色表を覚え、前の色が前と同じなら割合が違っても作り直さない。始めの色表は黒。
- マスクのある並びを前の色なし (CLR_NONE) で混ぜると、背景の色を使わず、一つおきの画素を透けさせる。16 ビットの帯だけは描く先の画素と混ぜる。
- 全ての並びは、混ぜるための作業用のビットマップをプロセスで一つ分け合う。幅か高さが足りないときだけ、頼まれた大きさそのもので作り直し、終わりの並びを消すと無くなる。16 ビットの帯に入らない大きさを前の色もマスクも無しで描くと、作り直したときだけ枠が黒くなり、他は前の画素が残る。

## 大きさの違うアイコンの ImageList_ReplaceIcon (guest/iconsize の golden、808、2026-12-25)

- 色の面 (上の 8 ビットも同じに扱う) は、伸縮してから上の 8 ビットの掛け算と背景の色を使う。
- 先の幅か高さが 1 か、元が先の 2 倍より大きい軸があれば、画素の中央 `(2o+1) × 元 ÷ (2 × 先)` を選ぶ。
- 元が両軸ともちょうど 2 倍なら 2×2 の平均 (切り捨て)。
- 他は端を合わせた双線形。行は下から数え、位置は `o × floor((元−1) × 65536 ÷ (先−1))`。縦の位置がちょうど行の上なら横は `(左 × (65536 − f) + 右 × f) >> 16`、他は二つの項を別々に切り捨てて足す。縦は前者の形で混ぜる。
- マスクは、伸びる軸は画素の中央を選ぶ。縮む軸は元の位置 `i` を `(i × 先 + (元−1)/2) ÷ 元` へ畳み (先の外は落ちる)、畳まれた画素のどれかが透けなければ透けない。
- 色の面の無いアイコンは、XOR の半分もマスクと同じに伸縮する。
- 大きさの違うアイコンを足せると、最後のエラーは ERROR_INVALID_HANDLE (6) になる (同じ大きさなら変えない、guest/imageicon)。

## ImageList_ReplaceIcon (guest/iconlist・iconback の golden、808、2026-12-25)

- 番号 -1 は終わりに足して番号を返す。数以上の番号と -2 は -1 で、最後のエラーは変わらない。NULL の並びは -1。
- NULL と消したアイコンは、番号を見る前に -1 と ERROR_INVALID_CURSOR_HANDLE (0x57A)。
- アイコンの色の面に上の 8 ビットのある画素があれば、全ての画素の色を `色 * 上の 8 ビット / 255` (切り捨て) にする (0 の画素は黒)。
- 16 色の並びへ上の 8 ビットのあるアイコンを足すと Windows はディザをかける (規則は測っていない)。sake は `Unsupported` にする。
- 背景の色の無い並びへは、その色の面 (上の 8 ビットも) とマスクを写す。色の面の無いアイコンは、XOR の半分を画像に、AND の半分をマスクにする。
- 16 ビットの並びは、背景の色を 5 ビットへ丸めた色に重ねてから丸める。
- 16 色の並びは、背景の色があってもそのまま写す。足した後の ImageList_Add は、並びに初めて足すときの ERROR_INVALID_HANDLE にしない。
- 背景の色のある他の並びへは、上の 8 ビットのある色の面は掛けた色を背景に重ね (マスクは色に使わないがマスクの帯へは写す)、無い面は透ける画素が背景と色の排他的論理和になる。
- ImageList_SetBkColor(CLR_NONE) は、透ける画素の色だけを 0 にし、上の 8 ビットは残す。

## ToolbarWindow32 の作成と大きさ (guest/toolbar.golden・toolbar6.golden)

7-Zip File Manager の使い方 (CreateWindowExW で 0x50000B00、TB_BUTTONSTRUCTSIZE、TB_SETIMAGELIST、TB_ADDBUTTONSW、TB_AUTOSIZE) を、版 5.82 と版 6 の manifest のプロセスで測った。

- 作成は親に WM_NOTIFYFORMAT (NF_QUERY) と WM_PARENTNOTIFY を送る。CCS_TOP を足し、TBSTYLE_FLAT なら TBSTYLE_TRANSPARENT (0x8000) も足す。
- クラスの様式は 0x4008 (CS_GLOBALCLASS | CS_DBLCLKS)。
- ボタンの幅は画像の幅と一番広い文字の幅の大きい方に 7、高さは画像の高さに 6 と、文字があれば文字の高さに 1 を足す。TB_GETPADDING は 0x00060007。画像の並びが無ければ画像は 16x16。区切りの幅は 8。
- CCS_NORESIZE の無い帯は親の幅に広がり、高さは作成と TB_ADDBUTTONSW の後は画像だけの高さ + 4、TB_AUTOSIZE の後は文字も数えた高さ + 4。TB_SETIMAGELIST は大きさを変えない。
- CCS_NODIVIDER の無い帯は上の 2 画素が非クライアントで、窓の高さはその分だけ大きい。
- 版 5.82 の TBSTYLE_FLAT の無い帯のボタンは上を 2 あける (版 6 はあけない)。

## CreateToolbarEx (guest/toolbarex.golden・toolbarex6.golden)

7-Zip File Manager の呼び方 (HINST_COMMCTRL の IDB_VIEW_SMALL_COLOR、一つのボタン、大きさ 0) と IDB_STD_SMALL_COLOR を測った。

- 幅 100・高さ 30 で ToolbarWindow32 を作る。CCS_NORESIZE の帯はこの大きさのまま、他は親の幅と高さ 28 (16x16 の画像 + 6 + 4 + 仕切り線 2) になる。
- ボタンは 16x16 の画像の大きさ (23x22)。画像の並びには IDB_VIEW_SMALL_COLOR で 12、IDB_STD_SMALL_COLOR で 15 の画像が入り、nBitmaps には依らない。画像の画素は Windows の絵なので、sake は持たず、TB_GETIMAGELIST を拒む。帯に描く絵は、IDB_VIEW_SMALL_COLOR の VIEW_PARENTFOLDER だけを sake の自前の簡単な絵にする (画素は実機と違う。まとめ役の Claude が 2026-12-31 からの一覧の絵の扱いに合わせて決めた。こたの決定ではないので、替えてよい)。他の画像を描くと拒む。
- TB_GETBUTTON は渡した TBBUTTON を返す。

## ToolbarWindow32 の描画 (guest/toolbarpaint.golden・toolbarpaint6.golden、CI の Windows Server 2025、2026-12-27)

WM_PAINT の wParam にメモリの DC を渡して描いた画素。16x16 の画像と文字のボタンを、版 5.82 と版 6 で測った。

- 版 5.82 の平らな帯は地を塗らない。版 6 の平らな帯はクライアントを面の色 (0xF0F0F0) で塗り、版 6 の平らでない帯は塗らない。
- 版 5.82 の平らでないボタンは、面の色に DrawEdge の EDGE_RAISED (BF_SOFT) の枠を持つ。版 6 は枠を描かない。
- 区切りは平らな帯だけが描く。版 5.82 は区切りの左から 3 の列が影の色、4 が明るい色。版 6 は 2 の列が 0x848484、3 が 0xF5F5F5。上下の 2 行は残す。
- 画像はボタンの横の中央、上から 3。文字は横の中央、画像の下の 1 行あけた所。
- 無効のボタンは、画像の透けない画素のうち白 (0xFFFFFF) でないもの (0xFEFEFE や 0xF0F0F0 は含む) と文字を影の色にする。版 5.82 は右下へ 1 ずらした明るい色を先に敷く。無効の文字は白黒の画素で描く。
- ImageList_AddMasked は、渡したビットマップのマスクの色の画素を黒にする (同じビットマップをもう一度足すと黒い地が残る)。

## ToolbarWindow32 のボタンの有効・無効 (guest/toolbar.golden・toolbar6.golden)

- TB_ENABLEBUTTON はボタンがあれば TRUE (状態が替わらなくても)、無ければ FALSE。TB_GETSTATE は fsState、TB_ISBUTTONENABLED は有効の旗 (4) だけ。無い番号はどちらも -1。

## SysListView32 の列の並び順 (guest/listorder.golden)

- 番号 i に列を足すと、i 以後の列の番号は一つ増える。新しい列は LVCF_ORDER の iOrder の位置 (列の数を超えれば末尾) に、LVCF_ORDER が無ければ位置 i に入る。
- LVM_GETCOLUMNORDERARRAY は数が列の数と同じときだけ TRUE で、左から順の列の番号を書く。違う数は FALSE で何も書かない。
- LVM_SETCOLUMNORDERARRAY も数が列の数と同じときだけ TRUE で並びを置き換え、違う数は FALSE で変えない。
- 項目を親に問わない一覧の LVM_SETITEMCOUNT は TRUE で、項目の数は替わらない (少ない数でも 0 でも)。

## 画面に出した SysListView32 の描き直し (guest/listrepaint.golden、CI の windows-2025、2027-01-02)

- 項目の状態が変わると、その行をクライアントの幅の全体で消去して描き直す。文字を替えた枡は、その枡の長方形だけ。
- 足した項目は、その行から下の全体。全ての項目を消すと、クライアントの全体。
- 描くときは、更新の領域に掛かる行の全ての枡を描く (持たない文字は枡ごとに LVN_GETDISPINFO で問う)。NM_CUSTOMDRAW の長方形は、
  更新の領域を囲む長方形の見出しより下の所。

## SysListView32 の列を問うのと消すの (guest/listcolumns.golden、CI の windows-2025、2027-01-02)

- LVM_GETCOLUMN は mask の欄だけを書く。無い列は何も書かず FALSE。fmt には HDF_STRING (0x4000) が付き、iImage は 0、iSubItem は足したときの値 (LVCF_SUBITEM が無ければ 0) のまま。入り切らない文字は NUL を含めて入る分だけ書く。
- LVM_DELETECOLUMN は後の列と表示の順を詰める。番号 0 でない列なら、項目のその番号の副項目の文字も詰まる。番号 0 の列を消しても項目の文字は変わらない。列の iSubItem は変わらない。
- 列を全て消した一覧の LVM_GETCOLUMNORDERARRAY は、数 0 の問いに TRUE。
- 番号が項目の数以上の LVM_GETITEMRECT は何も書かず FALSE。
- 画面に出した一覧の列を足すか消すと、見出しは全体を描き直す。

## 画面に出した SysListView32 の LVM_ENSUREVISIBLE (guest/listensure.golden、CI の windows-2025、2027-01-02)

- 全体が見えている項目は TRUE、無い項目 (-1 を含む) は FALSE。どちらも何も描き直さず、待っている更新の領域はそのまま。

## SysListView32 の列に入らない文字 (guest/listellipsis.golden、CI の windows-2025、2027-01-02)

- 項目の文字は DrawText の DT_END_ELLIPSIS と同じに、入る一番長い初めの部分に "..." を続ける。一字も入らなければ初めの一字に続ける。省いた文字は寄せ方に依らず左端から。
- 文字に使える幅は、初めの列が列の幅から文字の左端と 2 画素、他の列が左右の 6 画素ずつを引いたもの。
- 終わりの列の他は、列の外に出る分が見えない。終わりの列は列の外まで出る。
- 見出しは左右の 6 画素ずつを引いた幅で同じに省いて左端から描き、面の縁の内側の外は描かない。
- 選びの塗りは省く前の文字の幅で、列の幅で止まる。

## SysListView32 の項目の像の番号 (guest/listicon.golden)

- 像の番号を持たずに足した項目は 0。I_IMAGECALLBACK の項目は、LVM_GETITEM のたびに LVN_GETDISPINFO (LVIF_IMAGE) で親に問い、答えは覚えない。文字も親に問う項目は一度の知らせ (mask 3) で両方を問う。
- LVM_SETITEM で像の番号を替えると CHANGING と CHANGED の uChanged は LVIF_IMAGE。同じ番号なら CHANGING だけで、CHANGED は送らない。

## SysListView32 の LVM_SORTITEMS (guest/listsort.golden)

- 併合整列で比べる関数を呼ぶ: 前の半分 (端数は後ろ) を並べてから後ろを並べ、併合では答えが 0 以下なら前を先に取る。
- 項目の状態は項目に付いて行き、選びの起点も指していた項目に付いて行く。親への知らせは無く、答えは TRUE。

## ReBarWindow32 (guest/rebar.golden・rebar6.golden、CI の Windows Server 2025、2026-12-27)

7-Zip File Manager の使い方 (様式 0x56800649・拡張の様式 0x80 で作成、RB_SETBARINFO、ツールバーの子を持つ帯の RB_INSERTBANDW) を、版 5.82 と版 6 の manifest のプロセスで測った。

- 作成は親に WM_NOTIFYFORMAT (NF_QUERY) と WM_PARENTNOTIFY を送る。クラスの様式は 0x4008。
- 版 6 は WS_BORDER を外す。版 5.82 は WS_BORDER の枠を 2 画素にし、窓が枠より小さければクライアントの右は負 (-4) になる。
- 帯の幅は cxMinChild + 4。版 5.82 は左端から帯の間を 2、版 6 は左を 2、帯の間を 4 あけて詰め、クライアントの幅に入らなければ次の行にする。行に余る幅は版 5.82 は最後の帯、版 6 は最初の帯が取る。
- 子は帯の左端に置き、版 5.82 は右を 4、版 6 は行の最後の帯のほかで右を 4 あける。行の間は 2。
- 帯を足すときと WM_SIZE で、帯の順に RBN_CHILDSIZE を送り、親が返した rcChild に子を置く。版 6 は二行目より後の行を始める帯の RBN_AUTOBREAK を先に送る。
- 窓の高さが行の高さと枠に合わなければ直し、行の高さが変われば RBN_HEIGHTCHANGE を送って、もう一度 RBN_CHILDSIZE を送る。版 5.82 では MoveWindow にクライアントの高さを渡すと 4 足りないので、幅を替えるたびに直す。
- RB_GETBANDINFOW の cx は渡した値のままで、帯を広げても変わらない。
- 親が帯でない子 (guest/rebar.golden の foreign) は SetParent で帯へ付け替える。子の手続きは WM_SHOWWINDOW (0)、WM_WINDOWPOSCHANGING、WM_CHILDACTIVATE、画面の上で動けば WM_WINDOWPOSCHANGED、WM_SHOWWINDOW (1) を受ける。親が隠れていれば描き直しはしない。
- 子を置くのは SWP_NOZORDER の SetWindowPos で、子は WM_CHILDACTIVATE を受ける (大きさも位置も変わらなくても)。
- ツールバーの知らせ (WM_NOTIFY と WM_COMMAND) の行き先は、付け替えた後も作成の時の親のまま (CI の Windows でボタンを押して確かめた)。
- 帯は子の WM_COMMAND と WM_NOTIFY を親へ回す。WM_COMMAND の答えは 0、WM_NOTIFY の答えは親の答え。

ReBar の描画 (guest/rebarpaint.golden・rebarpaint6.golden、WM_ERASEBKGND と WM_PAINT の wParam の DC):

- 絵は WM_ERASEBKGND が全部描いて TRUE を返し、WM_PAINT は何も描かず 0 を返す。
- クライアントを塗る (版 5.82 は面の色、版 6 は白)。行ごとに行の下の端の行に暗い線 (版 5.82 は影の色、版 6 は 0xB4B4B4)、その下の行に明るい線 (版 5.82 は明るい色、版 6 は 0xF4F7FC) を引く。版 6 は最後の行の下の端の 1 行上も 0xDCDCDC にする。
- 同じ行の帯の間は、左の帯の右の端 (版 6 は 2 右) の列に暗い線、次の列に明るい線を、行の上から下の暗い線の行まで引く。

## 状態の帯 (guest/statusbar.golden・statusbar6.golden、CI の Windows Server 2025、2026-12-27)

7-Zip File Manager の使い方 (CreateStatusWindowW、SB_SETPARTS、SB_SETTEXTW、親の大きさが変わった後の WM_SIZE) を、版 5.82 と版 6 の manifest のプロセスで測った。

- 作成は親に WM_NOTIFYFORMAT (NF_QUERY) と WM_PARENTNOTIFY を送る。クラスの様式は 0x4009。
- 帯は親のクライアントの下の端に親の幅で置き、高さは版 5.82 が tmHeight + tmInternalLeading + 4 (20 より低くしない)、版 6 が tmHeight + 8 (作成時の Segoe UI 9pt ではそれぞれ 22 と 23)。WM_SIZE を受けると置き直し、MoveWindow で動かしても元の所へ戻る。
- 枠は左右 0、上 2、区画の間 2。-1 の区画は帯の右まで。
- 親に WS_THICKFRAME があるときは、右につまみの幅 (版 5.82 は 18、版 6 は 16) を残し、区画の左右の端はその左で止まる。WS_THICKFRAME の無い親 (子のパネル、固定の大きさの窓) では残さない。
- SB_SETTEXTW は無い区画に FALSE を返す。SB_SETPARTS は残る区画の文字を保つ。SB_GETRECT は無い区画に FALSE を返し、長方形を書かない。

描画 (guest/statuspaint.golden・statuspaint6.golden、WM_PAINT の wParam の DC):

- WM_SETFONT は版 5.82 では帯の高さをすぐ書体に合わせて置き直す。版 6 の帯の高さは変わらない。
- 版 5.82 は区画ごとに、左と上が影の色、右と下が明るい色の 1 画素の枠と、面の色の中身。区画の間と帯の上 2 行は塗らない。版 6 は地を塗らず、区画の右の端の列に 0xD7D7D7 の線 (下の端の行は除く)。
- 右の端が -1 の区画は、つまみがあれば枠を帯の右の端まで伸ばし、版 6 は線を引かない。
- 文字は区画の左から 2、区画の高さの中央。版 5.82 は枠の内側 (つまみのある区画は帯の右の端の 15 手前まで)、版 6 は SB_GETRECT の長方形の内側で切る。
- つまみは版 5.82 が右下の 12×12 の面の色の上に、明るい色 1 と影の色 2 の斜めの線を三本。版 6 は右下に 0xBFBFBF の 2×2 の点を三段の三角に並べる。

## ComboBoxEx32 (guest/comboex.golden・comboex6.golden)

- 作成の様式 0x50800042 のウィンドウは WS_BORDER を外して 0x50000042 になり、親に WM_NOTIFYFORMAT (NF_QUERY) を送る。クラスの様式は CS_GLOBALCLASS。
- 中は様式 0x56000413 の ComboBox (持ち主の描くドロップダウンリスト) と、その子の様式 0x54000080 の Edit で、番号はどちらも外のウィンドウのもの。
- 項目の高さは 18。版 6 の画像の並びの無いものだけ 15。ウィンドウの高さは項目の高さと 6 で、作成の大きさや SetWindowPos の高さは使わない。
- Edit の長方形 (中の ComboBox の座標): 版 5.82 は (3, 5)-(幅 - 19, 21)、版 6 は (4, 3)-(幅 - 20, 18)。16 画素の画像の並びを置くと左が 20 右へ寄り、版 6 は上下が 5 と 20 になる。
- CBEM_INSERTITEMW は CBEN_INSERTITEM を親に知らせる。知らせの番号は渡した番号 (-1) のまま。CB_RESETCONTENT は後ろの項目から順に CBEIF_LPARAM だけの CBEN_DELETEITEM を知らせて TRUE。Edit の文字は残る。
- CB_SETCURSEL と Edit の文字の変化は、親に CBN_EDITCHANGE の WM_COMMAND を送る。
- WM_SETTEXT (SetWindowTextW) は中の Edit の文字を置き換えて 1。NULL は空にする。選びは変わらない。
- CBEM_SETITEMW の項目 -1 は選びの欄の文字・画像・字下げ・lParam を置く。文字を一度でも置くと、以後の呼び出しは置いた文字を Edit へ書き直し、渡していない画像は値の無い画像 (-1) に戻る。置いたことが無ければ Edit の文字は変えない。CB_SETCURSEL は欄を変えない。無い項目は FALSE。
- CBEM_GETITEMW の項目 -1 の文字は Edit の今の文字。値の無い画像は CBEN_GETDISPINFOW (求めた画像の旗、番号 -1、呼び出し側の文字の場所と長さ) で親に尋ね、親の置いた値を返す。
- ReBarWindow32 の帯に入れると親が帯に替わる。cx が cxMinChild より大きい帯は、版 6 でも行の余る幅を取る。RB_GETBANDINFOW の cx は渡した値、cxHeader は 0。

## SysTreeView32 (guest/treeview.c、CI の windows-2025、隠れた親の下の高さ 100 の木)

- 既定の字下げは 19、項目の高さは 18。TVM_SETINDENT は 17 より小さくならない。TVM_SETITEMHEIGHT は前の高さを返し、奇数は一つ小さい偶数、-1 は 18。
- TVM_EXPAND で開くと TVN_ITEMEXPANDING と EXPANDED を知らせる (action は TVE_EXPAND)。一度開いた項目は、メッセージで開いても畳んでも知らせない。キーは毎回知らせる。
- メッセージで畳んだ中に選びがあれば、知らせ無しで畳んだ項目へ移る。子の無い項目の展開は 0。
- TVE_COLLAPSERESET は子孫を帰りがけの順に TVN_DELETEITEM して消し、開いた印を下ろす。
- 選びは SELCHANGING (0 でない答えで拒む)、移し、SELCHANGED。同じ項目は知らせ無しで 1。
- 消すのは帰りがけの順。選んでいた項目を消すと、次の兄弟へ SELCHANGING と SELCHANGED (移る前は無し)。全てを消すときは選び直さない。
- TVI_SORT は名前の順で最初に大きい兄弟の前。TVM_SORTCHILDREN は子があれば 1。
- WM_GETDLGCODE は 0x81。WM_KEYDOWN は先に TVN_KEYDOWN を知らせ (答えが 0 でなくても動く)、0 を返す。左右は畳み・展開と親子の移り、+ - * は展開と畳み、
  PageUp と PageDown は一度に見える数より一つ少なく移る。Enter は NM_RETURN。
- 項目の矩形の幅はクライアントの幅、名前の左端は字下げ × (深さ + TVS_LINESATROOT)。
- 名前の欄の幅は、画面の書体で測った幅に 4 を足したもの。行が一度に見える数を超えると WS_VSCROLL を付ける (クライアントは 200 から 183 になる)。
- クラスの様式は CS_GLOBALCLASS | CS_DBLCLKS。作成のときに親へ WM_NOTIFYFORMAT (NF_QUERY) を送る。
- 別の親を持つ項目の選びは、SELCHANGING の後で前の項目の選びの印を下ろしてから、畳んだ親を開く。最後の一つを消すときは選びの知らせが無い。
- 子があると申告した子の無い項目は、右キーでも TVN_ITEMEXPANDING を出す。
- WM_CHAR は打った字を足し、名前の始まりが合う項目を選んで 0。焦点の有無に依らない。前の字から 900 ミリ秒なら続き、1100 ミリ秒なら打ち直し
  (投函したメッセージの時刻で数え、送ったメッセージでは時刻が進まないので打ち直さない)。間の 920〜1100 ミリ秒は測っていないので止める。

## SysTreeView32 のマウス・キー・送り (guest/treemouse.golden、CI の windows-2025、2026-12-30)

- 押しは名前の上の左ボタンか右ボタンで SetCapture して待つ。離しや他のボタンの押しで終わり、押した点の前後 4 (右と下の端は含まない) の矩形を
  移動が出れば TVN_BEGINDRAGA か BEGINRDRAGA。移動の点は MSG の pt で、投函したマウスのメッセージ (0x200〜0x20E) の pt は lParam の点になる。
- 右の押しは、離した後に焦点を移して NM_RCLICK を知らせ、0 なら WM_CONTEXTMENU を GetMessagePos の点で既定の手続きへ渡す。
- WM_KEYDOWN と WM_SYSKEYDOWN は、VK_MENU の他はどのキーでも後で親へ WM_CHANGEUISTATE (UIS_CLEAR と UISF_HIDEFOCUS) を送る。WM_CHAR も同じ。
- 動くキーは Back・PageUp・PageDown・End・Home・左・上・右・下・テンキーの * + - だけで、他は何も変えない。Shift は変えない。Ctrl は上下・
  PageUp・PageDown・Home・End が送るだけで、他は何もしない。
- Ctrl でない Back・* + - は、続く WM_CHAR を一つ捨てて 1 を返す。TVN_KEYDOWN に 0 でない値を返したキーも一つ捨てる。一つのキーで捨てるのは一つ。
- 開いた項目の下の最後の行が見えなければ、項目の行と、最後の行が下の端に入る行の小さい方まで送る。畳んだ中の項目を開くと末尾まで送る。
- WM_MOUSEWHEEL の回しは 120 で 3 行、余りは覚えて、覚えはプロセスの全ての木で一つ。

## SysTreeView32 の画像の一覧 (guest/treeimage.golden、CI の windows-2025、2026-12-31)

- TVM_SETIMAGELIST (TVSIL_NORMAL) は前の一覧を返す。付けると字下げは画像の幅に 3 を足した値まで、高さは画像の高さか 18 の大きい方まで広がる。
  外すと高さは 18 に戻り、字下げは残る。名前の左端と開くボタンと線は、画像の幅に 3 を足しただけ右へずれる。
- 画像は行の上下の中央に、名前の左端から幅と 3 だけ左へ描く。選びの項目は選びの画像の番号を使う。負の番号 (I_IMAGENONE) と一覧に無い番号は
  何も描かない。
- 画像の上の当たりは TVHT_ONITEMICON。名前の当たりは右の端の画素を含み、クライアントの右の外は幅より大きい点。
- 20 画素の画像の行 (字下げ 23) では開くボタンの半分の幅が (字下げ - 1) / 4。ボタンのある項目の下の線はボタンの外の 2 画素目から、右の線も同じ。
  線のある最初の根の項目は、下の点が偶数の行に揃い、中心の行が 4 で割って 2 余るときは右の点が列の一つ右から始まる。

## SysTreeView32 の書体 (guest/treefont.golden)

- WM_SETFONT の後の項目の高さは、書体の tmHeight に 3 を足して偶数に切り下げた値と画像の高さの大きい方。TVS_NONEVENHEIGHT は切り下げない。
- 奇数の高さの画像は偶数に切り上げて比べる。
- TVM_SETITEMHEIGHT で決めた高さは、書体と画像の一覧を替えても残る。
- 画像の一覧を付けて字下げが広がるのは、画像の幅に 3 を足した値が字下げを超えるときだけで、そのときは tmHeight に 2 を足した値も下回らない。
- WM_SETFONT の 0 は既定の書体を作り直し、WM_GETFONT は前と違うハンドルを返し、高さは 18 に戻る。

