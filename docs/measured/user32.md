## BeginPaint を呼ばない EndPaint と、描き直しを済ませない WM_PAINT (guest/endstray・enddisp.golden、808、2026-12-21、体験版 0b71)

- EndPaint の PAINTSTRUCT の hdc が NULL なら TRUE で、最後のエラーは ERROR_DC_NOT_FOUND (1425)。更新の領域は残り、次の UpdateWindow がまた WM_PAINT を送る。
- もう返した DC の EndPaint は TRUE で最後のエラーを変えない。GetDC の DC を渡しても TRUE で、その DC を返す (後の ReleaseDC は最後のエラーを変えずに 0)。
- WM_PAINT の手続きが BeginPaint も DefWindowProcA も呼ばずに戻ると、DispatchMessageA と UpdateWindow は、消去を求められていれば続けて WM_ERASEBKGND を一度送る。更新の領域は残って次の WM_PAINT が来るが、消去はもう来ない。WM_ERASEBKGND が 0 を返したら、後の BeginPaint の fErase が 1。DispatchMessageA の答えは WM_PAINT の手続きの結果のまま。

## CS_SAVEBITS・持ち主のあるモーダルのダイアログ (guest/savebits.golden・dlgowner.golden・dlgfirst.golden・dlgcombo.golden・dlgrich.golden、808、2026-12-21、体験版 2061)

- CS_SAVEBITS (0x800) は登録でき、GetClassInfoA もその様式を返す。隠れたポップアップと題名の欄のあるウィンドウを作って壊す間の
  メッセージ・長方形・最後のエラーは様式 0 のクラスと同じ
- DialogBoxParamA の hWndParent が隠れたダイアログ (WM_INITDIALOG の処理中) のとき、持ち主へ WM_CANCELMODE (まだ動いている)、
  WS_DISABLED を付けて WM_ENABLE (0) を送ってから、中のダイアログを作る。無い雛形なら何も送らない。どれも最後のエラーを変えない
- hWndParent が子のコントロールなら、その一番上の親が持ち主になる。GetParent・GetWindow(GW_OWNER)・GWL_HWNDPARENT はどれも持ち主
- DS_CENTER は持ち主でなく作業の領域の真ん中 (小さい中のダイアログの center_dx が 0)
- EndDialog は持ち主の WS_DISABLED を外して WM_ENABLE (1) を送ってから、中のダイアログへ SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING を送る
- プロセスで最初のダイアログは、WM_INITDIALOG の答え (真でも偽でも) の後で最後のエラーを 0 にする (WM_CHANGEUISTATE の入口で見える)。
  後のダイアログでは変わらない。最初の WS_TABSTOP の子の種類にはよらない (押しボタン・像と文字と刻んだ線と枠の Static・Edit・
  コンボボックス。guest/dlgcombo.golden・dlgowner.golden)。進み具合の棒を作るか riched32.dll (か riched20.dll) を読み込むとこの準備も済み、最初のダイアログでも変わらない (oncedialog.golden・
  dlgfirst.golden・dlgrich.golden)。uxtheme・msctf・ole32・oleaut32・usp10 の読み込みでは済まない
- 最初の GetSystemMetrics(SM_CXSIZE) の準備は、コンボボックス・進み具合の棒・RichEdit を持つダイアログだけが済ませる (riched32.dll の読み込みは済ませない)。他の子のダイアログの後の
  最初の SM_CXSIZE は最後のエラーを 0 にする (guest/dlgfirst.golden)。最初の GetSystemMetrics の準備はどのダイアログも済ませる
- Edit への EM_EXLIMITTEXT・EM_SETBKGNDCOLOR (RICHEDIT だけのメッセージ) は 0 を返し、最後のエラーを変えない

## ComboBox の中の Edit と FindWindowExA (guest/comboedit.golden、808、2026-12-20)

- FindWindowExA は親の直の子だけを Z 順に見る。ComboBox (CBS_DROPDOWN) の中の "EDIT" は見つかるが、ダイアログから "EDIT" を探しても ComboBox の中の Edit は当たらない。after に最後の子を渡すと 0。クラス NULL・題 "" (空の題の子) でも見つかる。見つかっても見つからなくても最後のエラーは変えず、何も送らない。
- 中の Edit は番号 0x3E9、クラス Edit、様式 0x50000380、拡張の様式 0、題は空、ComboBox の中の (3, 3) から右に SM_CXVSCROLL と 3、下に 3 を残す。
- ダイアログを開くと msctf.dll と uxtheme.dll が読み込まれる (開く前は読み込まれていない)。

## InvalidateRect の hWnd が NULL (guest/invalall.golden、808、2026-12-21、体験版 0b71)

- TRUE を返して最後のエラーを変えない。呼んでいる間も、後の UpdateWindow でも、200 ミリ秒の間メッセージを取り出しても、呼んだプロセスの見えるウィンドウに WM_PAINT・WM_ERASEBKGND は来ない (文書の「全てのウィンドウを無効にする」とは違う)。

## RichEdit 1.0 (riched32) のコントロール (guest/richedit.golden、808、2026-12-20)

- riched32.dll を読み込む前の GetClassInfoExA(NULL, "RichEdit") は ERROR_CLASS_DOES_NOT_EXIST で 0。読み込んだ後は RICHEDIT と RichEdit20A が在り (名前は大文字と小文字を区別しない)、様式 0x4088・追加のバイト 4・背景 6 (COLOR_WINDOW + 1)・アイコンとカーソルと小さなアイコンは 0、照会した名前のポインタをそのまま返す。RICHEDIT50W は無い (msftedit は読み込まれない)。
- 見えないダイアログの WM_INITDIALOG の中で CreateWindowExA("RichEdit", "", 0x50a10844, ...) は作れるが、最後のエラーを ERROR_ACCESS_DENIED にし、ダイアログへ WM_PARENTNOTIFY を一つ送る。様式は WS_VSCROLL を外した 0x50810844、拡張の様式は WS_EX_CLIENTEDGE、長方形はダイアログの縁の分だけ内に入る。WM_GETFONT は 0、EM_GETLIMITTEXT は 0x7FFF。
- RICHEDIT への WM_SETFONT は 1 を返して最後のエラーを ERROR_INVALID_HANDLE にし、後の WM_GETFONT は 0 のまま。EM_EXLIMITTEXT(0, 0x400000) は 0 を返し、上限を替える。
- 見えないダイアログの中の WS_VISIBLE のコントロールの ShowWindow(SW_HIDE) は 0x18、SetWindowPos(..., SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER) で同じ親の子の次へ移すのは TRUE、テンプレートから作った Edit の DestroyWindow は TRUE。どれも最後のエラーを変えず、ダイアログには何も送らない。

## SetKeyboardState (guest/kbstate.golden、808、2026-12-21、体験版 113f)

- 各バイトの 0x80 と 0x01 だけが残り、GetKeyboardState と GetKeyState の両方が答える。スレッドごと。最後のエラーは変えない。

## wvsprintfA (guest/wvsprintf.golden、808、2026-12-21、体験版 0b71)

- 書式は wsprintfA と同じで、引数を渡した番地から 4 バイトずつ読む。最後のエラーは変えない。

## ウィンドウのタイマの番号 0 (guest/timerzero.golden、808、2026-12-21)

- SetTimer(ウィンドウ, 0, ..) は成功して 1 を返す (番号 7 なら 7)。タイマは番号 0 のまま置かれ、WM_TIMER の wParam は 0、lParam は TIMERPROC (無ければ 0)、hwnd はそのウィンドウ。
- 番号 0 で 2 度置くと置き直し (どちらも 1、期限の後の WM_TIMER は一つ)。KillTimer(ウィンドウ, 0) は 1 度目 TRUE、2 度目 FALSE。どれも最後のエラーを変えない。

## カーソルの表示の数・隠れたウィンドウの MoveWindow・メニューの無いウィンドウの ShowWindow (guest/showcursor.golden・movewin.golden・showplain.golden、808、2026-12-20)

- ShowCursor の表示の数は 808 では -1 から始まる (最初の ShowCursor(FALSE) は -2)。CI の Windows は 0 から (マウスの有無で変わる)。ゲストは最初の数からの差だけを比べる。bShow で 1 ずつ増減し、新しい数を返す。最後のエラーは変えない。
- 題名の欄のある親の無いウィンドウは、隠れたままでも CreateWindowExA の直後に WM_DWMNCRENDERINGCHANGED (wParam 1) を取り出せる (見せたときや動かしたときではない)。
- 隠れた重なるウィンドウ (0x02CA0000) の MoveWindow(TRUE): WM_WINDOWPOSCHANGING (旗 0x14、後ろの窓 NULL) の既定の処理が WM_GETMINMAXINFO を送る。長方形が今と同じなら、それで終えて TRUE (最後のエラーは変えない)。違えば WM_NCCALCSIZE (wParam 1、WINDOWPOS の旗 0x181C、後ろの窓 NULL)、WM_WINDOWPOSCHANGED (旗 0x1C。既定の処理が WM_MOVE と WM_SIZE をこの順に送る) を送る。最初の MoveWindow はその後で WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) を送り、プロセスで最初ならその前に最後のエラーを 0 にする。2 度目に違う長方形へ動かすときは WM_GETICON を送らず、最後のエラーも変えない。
- メニューの行の無い、WM_SIZE と WM_MOVE をまだ送っていない枠つきの隠れたウィンドウへの ShowWindow(SW_SHOWDEFAULT) は、メニューの行のあるウィンドウ (guest/showframed.golden) と同じ列から WM_UAHINITMENU を除いたもの。WM_NCACTIVATE の既定の処理が WM_GETICON を三つ送る (ウィンドウで最初の尋ね)。答えは 0、最後のエラーは 0。
- 808 の IME の振る舞い (WM_IME_SETCONTEXT が WM_IME_NOTIFY を送らず、WM_SETFOCUS・WM_NCPAINT・WM_ERASEBKGND で最後のエラーが 2) は CI の Windows と違うので、golden は CI の振る舞い (他の golden と同じ) に合わせた。
- MoveWindow(0x1234, ..) は 808 の他のプロセスのウィンドウを指したかもしれない (Windows は HWND の下の 16 ビットで引く) ので golden に入れていない。

## クラスのメニュー (guest/classmenu.golden は CI の Windows、guest/popmenu.golden、guest/classnomenu.golden は 808、2026-12-20)

- RegisterClassExA・RegisterClassA の lpszMenuName (資源の番号か名前) を覚え、メニューを渡さない CreateWindowExA は、クラスのモジュールのその資源のメニューを持つ (重なるウィンドウもポップアップも)。
- モジュールにその資源が無ければ、登録も作成も成功し、GetMenu は NULL。ASCII の名前・Shift_JIS の名前・番号 (7) のどれでも同じ。作る間のメッセージはメニューの無いウィンドウと同じで、スレッドの最初のウィンドウの作成の後の最後のエラーは 0。
- メニューを持つポップアップの WM_NCCALCSIZE は、題名の欄があれば WM_UAHINITMENU と項目ごとの WM_UAHMEASUREMENUITEM を送り、題名の欄が無ければ WM_UAHINITMENU だけを送る。どちらもクライアントはメニューの行の分だけ縮む。

## クラスの様式の読み書き (guest/classstyle.golden、808、2026-12-21、体験版 0b71)

- GetClassLongA(GCL_STYLE) は登録した様式。SetClassLongA(GCL_STYLE) は前の様式を返し、同じクラスの他のウィンドウと GetClassInfoA にすぐ見える。どちらも最後のエラーを変えない。CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS の組だけを測った。

## ゲストのクラスの子のウィンドウ (guest/childwin・childdlg・childlate・ownedtool.golden、808、2026-12-21)

- 作成: 子へ WM_NCCREATE・WM_NCCALCSIZE・WM_CREATE・WM_SIZE・WM_MOVE (親のクライアントの左上からの位置)、親へ WM_PARENTNOTIFY (下の語は
  WM_CREATE、上の語は番号の下の 16 ビット、lParam は子)、WS_VISIBLE なら子へ WM_SHOWWINDOW (1)。最後のエラーは変えない。
- WM_NCCREATE が 0 なら WM_NCDESTROY だけで 0。WM_CREATE が -1 なら DestroyWindow と同じ順で壊して 0。
- 破棄: WM_UAHDESTROYWINDOW、親へ WM_PARENTNOTIFY (WM_DESTROY)、WS_VISIBLE なら WM_SHOWWINDOW (0)、WM_DESTROY、WM_NCDESTROY。親と一緒に
  壊すときは WM_DESTROY と WM_NCDESTROY だけ。
- 見えない親の中の ShowWindow(SW_SHOW) は WM_SHOWWINDOW (1) だけで 0、二度目は何も送らずに 0x18。
- SetWindowPos(HWND_TOP・HWND_BOTTOM、0x13) は WM_WINDOWPOSCHANGING を送り、並びが変わるときだけ WM_WINDOWPOSCHANGED (0x181B) も
  送る。
- WS_EX_CLIENTEDGE のクライアントは四辺で 2 だけ内。

## システムの範囲のメッセージの PostMessageA (guest/postsys.golden、CI の Windows Server 2025、2026-12-22、体験版 4666 の 2 回目の起動)

- 番号 0x20000 以上は、宛先を確かめる前に ERROR_INVALID_PARAMETER で FALSE。0x400 から 0x1FFFF はそのまま積み、最後のエラーを変えない。
- WM_USER より下は、無効なウィンドウなら番号によらず ERROR_INVALID_WINDOW_HANDLE。有効なら番号で決まる: 多く (WM_COMMAND など) はそのまま積み、ポインタを渡すもの (WM_SETTEXT など) は ERROR_MESSAGE_SYNC_ONLY (1159)。WM_CREATE・WM_COPYDATA などは先に lParam の先を読み、読めなければ ERROR_NOACCESS、NULL なら 1159。0x38 と 0x53 は中身が 0 の構造体に ERROR_INVALID_PARAMETER。
- WM_CHAR・WM_DEADCHAR・WM_SYSCHAR・WM_SYSDEADCHAR・WM_IME_CHAR の wParam は下位の 1 バイト、WM_CHARTOITEM・WM_SETHOTKEY・EM_SETPASSWORDCHAR・WM_IME_COMPOSITION・WM_MENUCHAR・0x159 は下位の語だけになる (ANSI コードページ 1252)。
- CB_DIR と LB_DIR は wParam に 0x2000 (DDL_POSTMSGS) が付く。0x60 はウィンドウへなら 0x80000000 が付き、スレッドへならそのまま。
- hwnd が NULL の CB_GETLBTEXT と LB_GETTEXT は、最後のエラーが ERROR_INVALID_WINDOW_HANDLE で TRUE を返し、何も積まない。
- 0x3C は ERROR_ACCESS_DENIED、0x11B は ERROR_INVALID_MESSAGE、WM_GESTURE (0x119) は NULL の lParam に ERROR_INVALID_PARAMETER。
- ポインター・タッチ (0x230-0x257)、DWM と拡大率 (0x2E0-0x349)、DDE (0x3E0-0x3FF) は、でたらめな lParam での全番号の試しが実機のプロセスを STATUS_HEAP_CORRUPTION で落としたので測っていない。

## ダイアログと最後のエラー・像の Static (guest/oncedialog.golden・guest/dialog.golden の image、CI の Windows、2026-12-20)

- プロセスで最初のダイアログを作ると、GetSystemMetrics の初めての準備 (最後のエラーを 0 にする) と SM_CXSIZE の準備の両方が済む。後の GetSystemMetrics(0) と SM_CXSIZE は最後のエラーを変えない。
- DialogBoxParamA は毎回 WM_SETFONT の前に最後のエラーを 0 にする。子を作るときは msctls_progress32 (comctl32) だけが ERROR_INVALID_HANDLE (6) を残すので、WM_INITDIALOG は 6 で入る。他の子は変えない。
- 壊すときは 0x90 の前に最後のエラーを 0 にし、DialogBoxParamA から戻ったときの最後のエラーは 0。
- SS_BITMAP の Static への STM_SETIMAGE (IMAGE_BITMAP) は前の像 (初めは 0) を返し、最後のエラーを変えない。左上を動かさずにウィンドウとクライアントをビットマップの大きさにする (SS_REALSIZEIMAGE でも同じ)。様式は変えない。STM_GETIMAGE は今の像、二度目の STM_SETIMAGE は一度目の像を返す。

## ダイアログの一度だけの準備 (guest/childdlg・childdlgerr.golden、808、2026-12-21)

- WM_CHANGEUISTATE の前に最後のエラーを 0 にするのは、プロセスで初めてのダイアログだけ。先に comctl32 の棒 (msctls_progress32) を作って
  いれば、初めてのダイアログでもしない。
- SM_CXSIZE の準備を済ませるのは、棒か、WS_VSCROLL のある Edit・ComboBox を作るときだけ (どのダイアログでもではない)。

## デスクトップのウィンドウの DC (guest/deskdc.golden、808、2026-12-20)

- GetDC(GetDesktopWindow()) は画面の DC (GetDeviceCaps の PLANES 1、TECHNOLOGY DT_RASDISPLAY) を返す。ReleaseDC(デスクトップ, DC) は 1、同じ DC をもう一度返すと 0。ReleaseDC(NULL, デスクトップの DC) も 1。どれも最後のエラーを変えない。BITSPIXEL は画面の色の深さ (808 は 32)。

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

## モーダルのダイアログの表示・クリック・隠れた窓の置き直し (guest/dxmenu.golden・dxclick.golden・dxutwin.golden、808 と CI の Windows、体験版 4907)

- WM_INITDIALOG の後も終わっていないダイアログは、メッセージの列が空になったときに見せる: DM_GETDEFID、WM_CHANGEUISTATE、
  WM_SHOWWINDOW、WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED の順
- ボタンの上の左の押しは、ボタンが捕まえて押した見かけになる。中で離すと捕まえを放してから WM_COMMAND (BN_CLICKED) を親へ送る
- クライアントの大きさを変える旗 0 の SetWindowPos は、隠れた重なるウィンドウへ WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・前面にしない
  活性化・WM_WINDOWPOSCHANGED (旗 0x100A: 位置は同じ) の中の WM_SIZE の順に送る。大きさが同じなら WM_NCCALCSIZE と
  WM_WINDOWPOSCHANGED は無い
- 矢印のカーソルのクラスの窓の WM_SETCURSOR の既定の処理は、クライアント領域でも枠・題名の欄でも矢印を据えて FALSE を返す

## 一度だけの準備の前置きと枠を変えない拡張の様式 (808、2026-12-20)

- SetCursor・CharUpperA・SwapMouseButton は、プロセスで最初の GetSystemMetrics の準備を済ませない (guest/oncesetcursor・oncecharupper・swapbutton.golden: 後の最初の AdjustWindowRect(Ex) が最後のエラーを 0 にする)。三つとも最後のエラーを変えない。
- SwapMouseButton(FALSE) は入れ替えていない機械で 0 を返す (TRUE はシステムの設定を変えるので測っていない)。
- WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW は AdjustWindowRectEx の長方形を変えず、重なるウィンドウの長方形も拡張の様式 0 と同じ。GetWindowLongA(GWL_EXSTYLE) は渡した値に WS_EX_WINDOWEDGE を足したもの (guest/exbits.golden)。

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

## 大きさのある題名つきのポップアップの ShowWindow(SW_SHOW) (guest/showpoparea.golden、808、2026-12-21)

- 前に出る隠れたウィンドウを SW_SHOW で見せる順は、WM_SHOWWINDOW (1, 0)、WM_WINDOWPOSCHANGING (旗 0x43、続けて 0x3)、WM_ACTIVATEAPP、WM_NCACTIVATE (1)、WM_ACTIVATE (1)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (旗 0x10001843)。大きさと位置は作ったときに送ったので WM_SIZE と WM_MOVE は来ない。答えは 0、最後のエラーは 0。
- WM_NCACTIVATE の既定の処理は、ウィンドウで最初の一度だけ WM_GETICON を 2, 0, 1 の順に尋ねる。wParam が 1 でも 0 でも同じ。
- 見えて前にいるウィンドウへもう一度 SW_SHOW すると、何も送らず、答えは 0 でない値、最後のエラーは変わらない。
- CI の実機 (Windows Server 2025) は、前のゲストのウィンドウが前面を持ったまま終わるので、このゲストのプロセスは前面を取れない: WM_NCACTIVATE は 0 で、壊すときの WM_NCACTIVATE・WM_ACTIVATE・WM_ACTIVATEAPP・WM_KILLFOCUS が来ない (順を変えた二度の実行で同じ。scripts/ci/windows-2025/showpoparea.diff)。

## 太い枠の重なるウィンドウのシステムメニューと枠を変える SetWindowPos (guest/sysmenuthick.golden、808、2026-12-20)

- WS_OVERLAPPEDWINDOW (WS_CLIPCHILDREN つき) の隠れた重なるウィンドウの GetSystemMenu(FALSE) は、題名の欄のあるポップアップと同じ 7 つの項目 (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE) で、何度呼んでも同じハンドル。最後のエラーは変えない。
- GetMenuState: 区切りは 0x803、Windows の絵のある SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE は 0x20000000、SC_MOVE・SC_SIZE は 0 (最大化していない隠れたウィンドウでも SC_RESTORE は灰色にならない)。項目の名前は Windows の言語で変わる (808 は日本語)。
- InsertMenuItemA(位置 0): MIIM_TYPE と MFT_SEPARATOR は番号 0 の区切り (0x803)、MIIM_ID | MIIM_TYPE | MIIM_DATA (データ 0) は名前の項目を先頭に足して TRUE。最後のエラーは変えず、メッセージは送らない。
- 枠を変える SetWindowPos (0, 0, 0, 0): HWND_NOTOPMOST と 0x233 (SWP_NOOWNERZORDER つき) は WM_WINDOWPOSCHANGING (渡した旗)・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED を送り、WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の旗は 0x1a3f (SWP_NOZORDER・SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE を足す)。最後のエラーは変えない。HWND_TOP と 0x33 は列の初めに最後のエラーを 0 にし、旗は 0x183b (SWP_NOZORDER は足さない)。どちらも WINDOWPOS の後ろの窓は渡した値 (-2・0) でも自分でもない別のウィンドウ。
- ウィンドウで最初の枠の変化が SetWindowPos なら、その最後に WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) を送る (DrawMenuBar・SetMenu と同じ)。プロセスで最初の枠の変化だけが最後のエラーを 0 にする (2 つめのウィンドウでは 1234 のまま)。
- ウィンドウを 1936x1119 で作ると、画面 (808 は 2560x1440、CI は 1024x768) によって WM_GETMINMAXINFO の追う大きさで縮むかが変わるので、golden は 640x480 のウィンドウで取る。

## 子のウィンドウへの SetMenu (guest/childmenu.golden、CI の Windows、2026-12-20)

- ダイアログの中の見える子と隠れた子 (Edit) への SetMenu は、何も送らずに FALSE。メニューでない値 (0x1234) なら ERROR_INVALID_MENU_HANDLE (0x579)、NULL と正しいメニューなら ERROR_CHILD_WINDOW_MENU (0x59c)。メニューの確かめが子の確かめより先。
- 子の GetMenu は子の番号 (ダイアログの項目の番号、見える子 0x67・隠れた子 0x6a) を返す。

## 持ち主つきのフォームと道具のウィンドウ (guest/ownedform・ownedtool・formsys.golden、808、2026-12-21)

- 隠れた持ち主のあるフォームの SW_SHOWNORMAL: フォームへ WM_SHOWWINDOW・WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、最後のエラーを 0 に、持ち主へ
  並べ替えの WM_WINDOWPOSCHANGING (0x13)、フォームへ Z 順のもの、もう一度持ち主へ 0x13、フォームと持ち主へ WM_ACTIVATEAPP、フォームへ
  WM_NCACTIVATE・WM_ACTIVATE・フォーカス・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED・WM_SIZE・WM_MOVE。
- 活性のフォームを壊すと、WM_ACTIVATEAPP (0) はフォームの次に持ち主にも届く。
- 題名の欄とシステムメニューの、大きさを変える枠の無い重なるウィンドウ (最小化・最大化のボタンの有無によらない) のシステムメニューも 7 項目。
- 見えるウィンドウの列の間の最後のエラーは、WM_GETTEXT などを送る他のプロセスに書き換えられることがある (golden では書かない)。

## 持ち主のあるウィンドウ・IsIconic・空のクラス名 (guest/ownedpop.golden、808、2026-12-21、体験版 113f)

- 親に渡した親の無いウィンドウは持ち主になる。持ち主のある WS_POPUP は GetParent・GW_OWNER・GWL_HWNDPARENT が全て持ち主。
  作る間のメッセージは持ち主の無いポップアップと同じで、持ち主には何も届かない。
- IDI_APPLICATION のアイコンのクラスで最後のエラーを ERROR_INVALID_HANDLE にするのは、クラスで初めて作るウィンドウだけ
  (二つ目のポップアップは最後のエラーを変えない)。
- 持ち主を壊すと、持ち主の 0x0090 → 持ち主にしたウィンドウを丸ごと (0x0090・WM_DESTROY・WM_NCDESTROY) → 持ち主の WM_DESTROY・
  WM_NCDESTROY の順。最後のエラーは 0。
- 隠れたポップアップへの SetWindowPos(HWND_TOP, 0x233) は HWND_NOTOPMOST の 0x233 と同じ列。題名の欄の無いウィンドウは
  WM_GETICON を送らず、最後のエラーも変えない。
- IsIconic は最小化していないウィンドウで 0 (最後のエラーは変えない)、NULL と壊したウィンドウで 0 と ERROR_INVALID_WINDOW_HANDLE。
- 名前が空の文字列のクラスの登録は 0 と ERROR_INVALID_NAME (0x7b)。

## 様式 0 の重なるウィンドウ・親の無い STATIC・CallWindowProcA・CharPrevA (guest/ovlzero・ovlstatic・oncecharprev.golden、808、2026-12-21)

- CreateWindowExA の様式 0 (WS_OVERLAPPED) の重なるウィンドウは WS_CAPTION | WS_CLIPSIBLINGS (0x04C00000)、拡張の様式 WS_EX_WINDOWEDGE になる。大きさ 0 は WM_GETMINMAXINFO の ptMinTrackSize (136x39) に広がり、WM_NCCALCSIZE の既定の処理のクライアントは高さ 0 (8, 31)-(128, 31)。WM_GETMINMAXINFO の最大の大きさは画面に依るので、golden は既定のホストの画面 (1024x768) の値に替えた。
- クラス STATIC の同じ様式の親の無いウィンドウ (体験版 c02c の Inno Setup の起動の部分 "InnoSetupLdrWindow") も同じ様式・長方形になり、題名を持ち、GetClassNameA は "Static"。プロセスで最初のウィンドウなら最後のエラーは 0。題名の欄のある親の無いウィンドウとして WM_DWMNCRENDERINGCHANGED (1) を取り出せる。
- SetWindowLongA(GWL_WNDPROC) は最後のエラーを変えない。CallWindowProcA は前の (Static の) 手続きを呼び、最後のエラーを変えない。Static の手続きは WM_DWMNCRENDERINGCHANGED・WM_UAHDESTROYWINDOW・WM_DESTROY・WM_NCDESTROY に 0 を返す。
- DestroyWindow は WM_DESTROY の手続きが最後のエラーを 1234 にしても、WM_NCDESTROY の前に 0 にする (壊すウィンドウ。子孫の WM_NCDESTROY は測っていない)。
- CharPrevA は最後のエラーを変えず、プロセスで最初の GetSystemMetrics の準備を済ませない (後の AdjustWindowRectEx が最後のエラーを 0 にする)。

## 画面の設定 (guest/screen.golden、CI の Windows、体験版 4907)

- ENUM_REGISTRY_SETTINGS は ENUM_CURRENT_SETTINGS と同じ値。装置名は `\\.\DISPLAY1` (大文字と小文字は同じ) が NULL と同じ
- 無い装置名・空の名前・`DISPLAY1`・終わりを越えた番号は FALSE で、最後のエラーを変えず、dmSize (124) と dmDriverExtra (0) だけを書く

## 見えるポップアップの SetWindowPos (SWP_NOZORDER) (guest/swpmove.golden、808、2026-12-21、体験版 f5b8)

- ShowWindow(SW_SHOWDEFAULT) で見せた大きさ 0 の題名の欄のあるポップアップ (0x82CA0000) に SetWindowPos(NULL, 0x6d, 0x3a, 0x326, 0x275, SWP_NOZORDER): WM_WINDOWPOSCHANGING (渡した値、旗 4、後ろの窓 NULL。既定の処理はポップアップなので WM_GETMINMAXINFO を送らない)、WM_NCCALCSIZE (wParam 1、最初の長方形は新しい長方形)、WM_NCPAINT (wParam 1、lParam 0)、WM_ERASEBKGND (黒いブラシで 1)、WM_WINDOWPOSCHANGED (同じ値・旗 4。既定の処理が WM_MOVE (クライアントの左上) と WM_SIZE を送る) の順。
- 送る間の最後のエラーは呼ぶ前の値のまま。返すのは TRUE で、返った後の最後のエラーは 0。後に WM_PAINT が一つ来る (消去は済んでいるので WM_ERASEBKGND は来ない)。
- WM_PAINT を取り出した後に同じ引数でもう一度 (pos2・pos3。今の長方形と同じ) 呼ぶと WM_WINDOWPOSCHANGING (同じ値、旗 4) だけを送って TRUE。最後のエラーは呼ぶ前の値のまま (0 にしない)。
- 808 では WM_SETFOCUS の入口のエラーが 2 (IME の違い)。golden は CI の形 (6) に置き換えた。

## 見える親の中の子を見せる・隠す・壊す順 (808、2026-12-21。sake は断る)

golden には入れていない (他のプロセスに最後のエラーを書き換えられる)。測った順だけを残す。

- SW_SHOW: 子へ WM_SHOWWINDOW (1)・WM_WINDOWPOSCHANGING (0x57)、親へ WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED (0x1857)。0 を返す。最初の
  WM_PAINT の中で WM_NCPAINT (1) と WM_ERASEBKGND が来る。UpdateWindow(子) は親の更新の領域から子の下を除く。
- 隠すとき: WM_SHOWWINDOW (0)・WM_WINDOWPOSCHANGING (0x97)、親へ WM_ERASEBKGND、WM_WINDOWPOSCHANGED (0x1897)。0x18 を返し、親に WM_PAINT が来る。
- WS_VISIBLE の作成は WM_PARENTNOTIFY の後に見せる順、見える子の破棄は WM_PARENTNOTIFY の後に隠す順、その後に WM_DESTROY・WM_NCDESTROY。

## 隠れたウィンドウの MoveWindow と、子の ShowWindow(SW_HIDE) (guest/topmove.golden・childmove.golden・dlgchild.golden・edgesmall.golden、808、2026-12-21、体験版 2061)

- MoveWindow は、重なるウィンドウも見えない親の中の子も同じ列: WM_WINDOWPOSCHANGING (旗 0x14、bRepaint が偽なら 0x1C)、大きさが変わるときだけ
  WM_NCCALCSIZE (wParam 1)、WM_WINDOWPOSCHANGED (隠れているので、bRepaint によらず 0x1C)。位置だけなら旗に SWP_NOSIZE と SWP_NOCLIENTSIZE (0x81D)
  で WM_MOVE だけ、大きさだけなら SWP_NOMOVE と SWP_NOCLIENTMOVE (0x101E、WM_NCCALCSIZE には 0x181E) で WM_SIZE だけが続く
- WM_GETMINMAXINFO は重なるウィンドウだけに来る。子の WINDOWPOS と NCCALCSIZE_PARAMS の三つの長方形は、親のクライアントの左上からの座標
  (作るときの wParam 0 の長方形は画面の座標)。最後のエラーは変えない (重なるウィンドウの最初のアイコンの問い合わせだけが 0 にする)
- 親を動かすと、子は親のクライアントと一緒に動き、何も受け取らない
- 見えない親の中の WS_VISIBLE の子を SW_HIDE で隠すと WM_SHOWWINDOW (0) だけが来て 0x18。もう隠れていれば何も来ずに 0。UpdateWindow は何も送らず 1
- WM_NCCALCSIZE の既定の処理は、枠と題名の欄を除いた後の幅と高さが、どちらも 4 以上のときだけ WS_EX_CLIENTEDGE の 2 ずつを四辺から除く。足りなければ
  縁を除かない。枠と題名の欄は足りなくても除き、右下を左上に揃える (WS_BORDER と WS_EX_CLIENTEDGE の両方のポップアップも同じ順。golden には入れていない)
- EndDialog の後の WM_UPDATEUISTATE は、最後の入力がキーかマウスかで来たり来なかったりする (golden には書かない)

## 題名の欄のアイコンを尋ねる一度 (guest/dragaccept.golden、808、2026-12-20)

- 題名の欄のあるメニューの無いウィンドウへの WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) はウィンドウごとに一度だけ。枠の変化 (DrawMenuBar・SetMenu・SWP_FRAMECHANGED)、DefWindowProcA(WM_NCACTIVATE)、DefWindowProcA(WM_STYLECHANGED) のうち最初のものが送り、後のものは送らない (WM_NCACTIVATE の後の DrawMenuBar、DragAcceptFiles の後の WM_NCACTIVATE・DrawMenuBar は WM_GETICON を送らない)。
- 最後のエラーを 0 にするのはプロセスで最初の一度だけで、どの呼び出しが尋ねたかによらない (最初のウィンドウの WM_STYLECHANGED が 0 にした後は、別のウィンドウの最初の DrawMenuBar も 1234 のまま)。
- DefWindowProcA(WM_STYLECHANGED) は様式が変わらなければ何も送らない。拡張様式が変わった、まだ尋ねていない隠れたウィンドウで WM_GETICON を送る。
