
## 区切りとメニューの項目の印 (guest/menusep.golden)

- 資源の名前の空の項目は灰色で選べない項目 (MF_GRAYED | MF_DISABLED) になり、サブメニューでなければ区切り (MF_SEPARATOR) に
  なる。区切りは資源の番号を持ち (0 でも 11 でも)、GetMenuItemID はその番号、GetMenuStringA は 0 (最後のエラーは変えない)。
  名前の空のサブメニューはサブメニューのまま灰色で選べない。
- GetMenuState は MF_GRAYED (1)・MF_DISABLED (2)・MF_CHECKED (8)・MF_SEPARATOR (0x800) の和に、サブメニューなら
  (項目の数 << 8) | MF_POPUP を足す (印のあるサブメニュー 0x21B も)。
- MF_BYCOMMAND は区切りも番号で見つけ、位置の順にサブメニューの中を先に探す (番号 0 の DeleteMenu は入れ子の区切りを消す)。
- CheckMenuItem は区切りとサブメニューの項目にも印をつけ、前の印 (8 か 0) を返す。MF_GRAYED は見ない。無い項目は -1 (エラーは
  変えない)、メニューでないハンドルは -1 と ERROR_INVALID_MENU_HANDLE。
- EnableMenuItem は灰色と選べないを旗のとおりにし (MF_ENABLED は両方外す)、前の二つの和を返す。MF_CHECKED は見ない。
- AppendMenuA: MF_STRING と MF_GRAYED | MF_CHECKED は名前の項目、MF_SEPARATOR は灰色で選べない区切り (番号を持つ)、MF_POPUP は
  サブメニュー。どれも TRUE で最後のエラーを変えない。メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE。

## モーダルのダイアログとシステムのコントロール (guest/dialog.golden、CI の Windows、code page 1252)

- DialogBoxParamA の無いテンプレートは -1 と ERROR_RESOURCE_NAME_NOT_FOUND (0x716)。
- ダイアログの手続きが受けるのは WM_SETFONT (フォント、0) と WM_INITDIALOG (最初の WS_TABSTOP の子、引数) だけ。作成の
  メッセージは届かない。WM_INITDIALOG の中で EndDialog すると、続けて WM_CHANGEUISTATE (3, 0)・0x0090・WM_DESTROY・
  WM_NCDESTROY が届き、最後の EndDialog の値が最後のエラー 0 で返る。テンプレートのフォントは壊した後で消える
  (GetObjectA が 0)。
- 様式 0x90CA08C0 は 0x84CA08C4 (WS_VISIBLE を外し WS_CLIPSIBLINGS・DS_3DLOOK を足す)、拡張の様式は 0x10101。枠の内側の幅は
  左右 8・上 31・下 8。DS_CENTER は作業の領域の真ん中に切り捨てで置く。
- テンプレートの 8 ポイントの書体は高さ -11・太さ 400。基準の単位は書体の英字の幅の (和 / 26 + 1) / 2 と tmHeight
  (測ったフォントで 6 × 12)。座標は四つとも別々に MulDiv する。GetDialogBaseUnits は 0x00100008。
- 子は WS_EX_NOPARENTNOTIFY を足す。DS_3DLOOK はどのコントロールの WS_BORDER も外して WS_EX_CLIENTEDGE にする。
  ComboBox は WS_VSCROLL を外し CBS_HASSTRINGS を足し、高さは tmHeight + 8。中の Edit は番号 1001、様式 0x50000380、
  拡張 0、(3, 3, cx - 3 - 17, cy - 3)、WM_GETDLGCODE 0x89。msctls_progress32 は WS_BORDER を WS_EX_STATICEDGE に替える。
  SS_ETCHEDHORZ は WS_EX_STATICEDGE で高さ 2・幅 - 2、SS_ETCHEDVERT は幅 2・高さ - 2、SS_ETCHEDFRAME と SS_GRAYFRAME は
  縁が無い、SS_SUNKEN は WS_EX_STATICEDGE。SS_BITMAP と刻んだ線は WM_GETFONT が 0。
- WM_GETDLGCODE: Static 0x100、押しボタン 0x2020、既定の押しボタン 0x2010、複数行の Edit 0x8D、ComboBox 0x81、
  進み具合の棒 0。DM_GETDEFID は 0x534B0001 (DC_HASDEFID と番号)。
- GetDlgItem の無い番号は ERROR_CONTROL_ID_NOT_FOUND (0x58D)。SetDlgItemTextA は子があれば最後のエラーを 0 にする。
- EndDialog は呼ぶたびに WM_WINDOWPOSCHANGING (旗 0x97、後ろ 0) を送って TRUE、最後のエラーは変えない。

## ダイアログと最後のエラー・像の Static (guest/oncedialog.golden・guest/dialog.golden の image、CI の Windows、2026-12-20)

- プロセスで最初のダイアログを作ると、GetSystemMetrics の初めての準備 (最後のエラーを 0 にする) と SM_CXSIZE の準備の両方が済む。後の GetSystemMetrics(0) と SM_CXSIZE は最後のエラーを変えない。
- DialogBoxParamA は毎回 WM_SETFONT の前に最後のエラーを 0 にする。子を作るときは msctls_progress32 (comctl32) だけが ERROR_INVALID_HANDLE (6) を残すので、WM_INITDIALOG は 6 で入る。他の子は変えない。
- 壊すときは 0x90 の前に最後のエラーを 0 にし、DialogBoxParamA から戻ったときの最後のエラーは 0。
- SS_BITMAP の Static への STM_SETIMAGE (IMAGE_BITMAP) は前の像 (初めは 0) を返し、最後のエラーを変えない。左上を動かさずにウィンドウとクライアントをビットマップの大きさにする (SS_REALSIZEIMAGE でも同じ)。様式は変えない。STM_GETIMAGE は今の像、二度目の STM_SETIMAGE は一度目の像を返す。

## 子のウィンドウへの SetMenu (guest/childmenu.golden、CI の Windows、2026-12-20)

- ダイアログの中の見える子と隠れた子 (Edit) への SetMenu は、何も送らずに FALSE。メニューでない値 (0x1234) なら ERROR_INVALID_MENU_HANDLE (0x579)、NULL と正しいメニューなら ERROR_CHILD_WINDOW_MENU (0x59c)。メニューの確かめが子の確かめより先。
- 子の GetMenu は子の番号 (ダイアログの項目の番号、見える子 0x67・隠れた子 0x6a) を返す。

## クラスのメニュー (guest/classmenu.golden は CI の Windows、guest/popmenu.golden、guest/classnomenu.golden は 808、2026-12-20)

- RegisterClassExA・RegisterClassA の lpszMenuName (資源の番号か名前) を覚え、メニューを渡さない CreateWindowExA は、クラスのモジュールのその資源のメニューを持つ (重なるウィンドウもポップアップも)。
- モジュールにその資源が無ければ、登録も作成も成功し、GetMenu は NULL。ASCII の名前・Shift_JIS の名前・番号 (7) のどれでも同じ。作る間のメッセージはメニューの無いウィンドウと同じで、スレッドの最初のウィンドウの作成の後の最後のエラーは 0。
- メニューを持つポップアップの WM_NCCALCSIZE は、題名の欄があれば WM_UAHINITMENU と項目ごとの WM_UAHMEASUREMENUITEM を送り、題名の欄が無ければ WM_UAHINITMENU だけを送る。どちらもクライアントはメニューの行の分だけ縮む。

## 一度だけの準備の前置きと枠を変えない拡張の様式 (808、2026-12-20)

- SetCursor・CharUpperA・SwapMouseButton は、プロセスで最初の GetSystemMetrics の準備を済ませない (guest/oncesetcursor・oncecharupper・swapbutton.golden: 後の最初の AdjustWindowRect(Ex) が最後のエラーを 0 にする)。三つとも最後のエラーを変えない。
- SwapMouseButton(FALSE) は入れ替えていない機械で 0 を返す (TRUE はシステムの設定を変えるので測っていない)。
- WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW は AdjustWindowRectEx の長方形を変えず、重なるウィンドウの長方形も拡張の様式 0 と同じ。GetWindowLongA(GWL_EXSTYLE) は渡した値に WS_EX_WINDOWEDGE を足したもの (guest/exbits.golden)。
