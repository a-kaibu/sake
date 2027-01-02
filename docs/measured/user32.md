## 256 色のカーソルの資源 (guest/cursor8.golden、808、2026-12-21)

- 32x32・8 ビット (256 色の表) の一つだけの組の LoadCursorA は白黒の像と同じ: 最後のエラーを 0 にして共有のハンドルを返し、二度目も同じ。
  SetCursor と DestroyCursor は最後のエラーを変えず、DestroyCursor の後も同じハンドルが返る。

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

## ChangeDisplaySettingsA の試し (CDS_TEST)

2026-12-21 に 808 (2560x1440) と CI の Windows (1024x768、`guest/cdstest.golden`) で測った。

- 答えは DISP_CHANGE_SUCCESSFUL (0) か DISP_CHANGE_BADMODE (-2) だけ。8・16 ビットを求めた試しだけが最後のエラーを
  ERROR_NO_MORE_FILES (18) にする。
- dmFields に縦か横の片方だけを立てると、もう片方は今の画面の大きさになる。dmFields が 0 か DEVMODEA が NULL なら成功。
- dmBitsPerPel の 24 は 32 と同じ。0・1・4・15・64 は無い設定。dmDisplayFrequency の 0 は無い設定。1 (装置の既定) は CI (64 Hz だけの
  画面) では成功、808 (60・75・100 Hz) では失敗。
- dmSize が 0x26 までなら成功、0x27 から 0x7B までは縦横の試しが失敗、0x7C から 0xF000 までは同じ答え。0xFFC0 からは
  呼び出しの中でヒープを壊して落ちる (808 と CI の両方)。dmDriverExtra は 0xF000 まで答えを変えない。
- 体験版 4025 は DEVMODEA をスタックに置いて dmSize を書かずに呼ぶ。DirectDraw の EnumDisplayModes の呼び返しで同じ位置のスタックに残る語は、
  808 では 0 か 0x20 (dmFields に届かない dmSize) で、どのモードの試しも成功になる。呼び返しは EnumDisplayModes の入口より
  0x280 バイト低い所で呼ばれるので (docs/measured/ddraw.md)、読むのは起動のウィンドウの手続きの残りより下の語になる。

## ChangeWindowMessageFilter (guest/msgfilter.golden、808、2026-12-21、体験版 c02c)

- MSGFLT_ADD (1): WM_COPYDATA・登録したメッセージ・0x400・0 は TRUE。同じメッセージを二度足しても二度とも TRUE。
- MSGFLT_REMOVE (2): 足したメッセージは TRUE。除いた後にもう一度除くと FALSE と ERROR_INVALID_PARAMETER (87)。
- 0x10000 を足す、指定 0・3: FALSE と 87。
- TRUE の時は最後のエラーを変えない。3 回とも同じ (sha256 E9888742…、642 バイト)。
- 測っていない: 一度も足していないメッセージを除く、4 以上の指定、0x10000 以上を除く (sake は `Unsupported`)。

## ComboBox の中の Edit と FindWindowExA (guest/comboedit.golden、808、2026-12-20)

- FindWindowExA は親の直の子だけを Z 順に見る。ComboBox (CBS_DROPDOWN) の中の "EDIT" は見つかるが、ダイアログから "EDIT" を探しても ComboBox の中の Edit は当たらない。after に最後の子を渡すと 0。クラス NULL・題 "" (空の題の子) でも見つかる。見つかっても見つからなくても最後のエラーは変えず、何も送らない。
- 中の Edit は番号 0x3E9、クラス Edit、様式 0x50000380、拡張の様式 0、題は空、ComboBox の中の (3, 3) から右に SM_CXVSCROLL と 3、下に 3 を残す。
- ダイアログを開くと msctf.dll と uxtheme.dll が読み込まれる (開く前は読み込まれていない)。

## CreateIconIndirect と DestroyIcon (guest/iconmade.golden、808、2026-12-23、2 回同じ、sha256 9642A8F1…)

- 面は写すので、元のビットマップを消しても DC に選んであっても作れる。ただし DC に選んであるマスクは全て 0 になる。
- アイコンの熱点は渡した値でなく (幅/2, 高さ/2)。カーソルの熱点は、絵の外でも負でも渡した値のまま。fIcon は 0 でなければアイコンで、GetIconInfo は 1 を返す。
- 32 ビットの色の面は上の 8 ビットも残る (GetIconInfo の hbmColor に出る)。24・16・8・4・1 ビットの面は 32 ビットに広げ、上の 8 ビットは 0。32 ビットのマスクは、白の画素だけが 1。
- 色の面が NULL なら、マスクの上の半分が AND、下の半分が XOR の面。高さ 7 のマスクの絵の高さは 3 で、GetIconInfo は 7 行の hbmMask をそのまま返す。
- 色の面とマスクの大きさが違うと (マスクが二倍の高さでも) NULL と ERROR_INVALID_PARAMETER。マスクが NULL か消したハンドル、色の面が消したハンドルなら NULL で最後のエラーは変わらない。
- DestroyIcon と DestroyCursor は、アイコンもカーソルも消せる。消した後の DestroyIcon・DestroyCursor・GetIconInfo は FALSE と ERROR_INVALID_CURSOR_HANDLE。

## CreateWindowExA の CW_USEDEFAULT (guest/cwdefault.golden、CI の Windows、2026-12-26)

重なるウィンドウだけ。画面 1024x768、作業の領域の高さ 720 で測り、作業の領域を SPI_SETWORKAREA で 1024x768・800x600・1000x500・
640x480・1001x501・500x700 に替えた試しで式を確かめた。

- 大きさの指定 (cx) が CW_USEDEFAULT なら幅は作業の領域の 3/4、高さは (作業の領域の高さ − 28) の 3/4 (半分は切り上げ)。cy は見ない。
  cx を渡して cy だけが CW_USEDEFAULT なら、cy はその値のまま (高さは最小の 39 になる)。
- 位置の指定 (x) が CW_USEDEFAULT なら y は見ず、(26n, 26n) に置く。n は 1, 1, 2, …, k を繰り返し、k は大きさが CW_USEDEFAULT の
  ウィンドウが右は作業の領域、下は作業の領域より 28 上に収まる最後の段。画面からはみ出す大きさなら左上を戻す (0 まで)。
- x を渡して大きさが CW_USEDEFAULT なら、次に重ねる位置に置いたウィンドウの右下までの大きさになり、段は進まない。
- x を渡して y だけが CW_USEDEFAULT なら、上は -32768。
- 段は他のプロセスのウィンドウでも進むので、guest は最も後ろの段まで作ってから測る。sake は 1 段目から始める。

## メニューの行の右寄せ (guest/menuright.golden、CI の Windows、2026-12-26)

MFT_RIGHTJUSTIFY (MF_HELP) の初めの項目から後ろを、後ろから順に行の右の端 (ウィンドウの幅 − 枠) へ詰める。詰めた位置は
行をまたいで続き、並べた位置と符号の無い数として比べて大きいときだけ移す。折り返した前の行の項目は、詰めた位置が負なら
ウィンドウの左の外へ移り、0 以上で並べた位置より左なら動かない。行の上下と折り返しは右寄せの無いときと同じ。

## DisableProcessWindowsGhosting (guest/noghost.golden、808、2026-12-21、体験版 c02c)

- 二度続けて呼んでも、どちらも最後のエラーを変えない (呼ぶ前の 1234 のまま)。3 回とも同じ (sha256 2B219D1D…、78 バイト)。

## EDIT を受け継いだ見える入力欄 (guest/wizedit.ja-golden、808、2026-12-22、体験版 c02c)

版 6 の manifest のあるプロセスで、様式 0x440100C0・拡張の様式 0x200 の欄。COLOR_HIGHLIGHT は配色で違う (808 は 0078D7) ので、絵では `H` と書く。

- WM_CREATE は親へ EN_UPDATE・EN_CHANGE の WM_COMMAND、WM_NOTIFYFORMAT、WM_QUERYUISTATE を送って 1。
- 作ったばかりの欄はシステムの書体で余白が無く、WM_SETFONT が左右の余白を 1 にする。アプリの最初の欄の最初の WM_SETFONT だけが最後のエラーを 0 にする。
- 書式の長方形は、クライアントの左右の 1 の内側から余白を除いた幅で、高さは文字の升。升の上下に 1 が空くときだけ上端が 1。
- EM_GETSEL は文字で数える (バイトでない)。全てを選ぶと挿入点は文字の右の端で、選びの背景はその 1 ピクセル先まで。
- 見えるフォームの SC_CLOSE を EnableMenuItem (MF_ENABLED) で選べるようにすると、元から選べるので 0 を返し、フォームへ何も送らない。

## GetIconInfo (guest/iconinfo.golden、808、2026-12-22、体験版 9ecf)

- 白黒のカーソルは AND の面の下に XOR の面を続けた高さ二倍の 1 ビットの hbmMask だけで、hbmColor は NULL。色のカーソルは 1 ビットの AND の面と、上の 8 ビットが 0 の 32 ビットの色の面。呼ぶたびに別のビットマップ。
- 無いか壊したカーソルは何も書かず FALSE と ERROR_INVALID_CURSOR_HANDLE。成功は最後のエラーを変えない。

## GetQueueStatus と付け足しの値 (guest/rawinput.golden、808、2026-12-22、体験版 35b2)

- GetQueueStatus の上の 16 ビットは今列にある種類、下は前に確かめた後で入った種類で、尋ねた種類の下の印は消える。
  知らない旗は ERROR_INVALID_FLAGS で 0。
- 付け足しの値はスレッドの列ごと。投函・タイマのメッセージを取り出すと 0、入力なら SendInput の dwExtraInfo になる。何も
  取り出せない PeekMessage と、SendMessage は変えない。

## InvalidateRect の hWnd が NULL (guest/invalall.golden、808、2026-12-21、体験版 0b71)

- TRUE を返して最後のエラーを変えない。呼んでいる間も、後の UpdateWindow でも、200 ミリ秒の間メッセージを取り出しても、呼んだプロセスの見えるウィンドウに WM_PAINT・WM_ERASEBKGND は来ない (文書の「全てのウィンドウを無効にする」とは違う)。

## LoadCursorFromFileA (curfile.golden、2026-12-21、日本語版 Windows 808)

- 32x32 の 16 色と白黒の .cur は新しいハンドルになり (同じファイルを二度読めば別のハンドル)、最後のエラーは 0。.ico も読める。読んだ直後にファイルを消せる。
- 無いファイルも、途中のディレクトリの無い道筋も ERROR_FILE_NOT_FOUND。共有を許さずに開いてあるファイルは ERROR_SHARING_VIOLATION。空のファイルは ERROR_FILE_INVALID。
- 4 バイト、像の無い見出し、像に 1 バイト足りないもの、カーソルでない中身は NULL で、最後のエラーは 0。

## MsgWaitForMultipleObjects (guest/msgwait.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- 「新しい入力」は、最後に選び方の無い (hwnd が NULL で番号の範囲が無い) PeekMessageA をした後に入ったもの。取り除かない PeekMessageA でも消える (post.peeked)。MsgWaitForMultipleObjects 自身は消さない (post.again)。QS_KEY だけを待つと投函は数えない (post.keyonly)。
- 新しい入力は、シグナルの対象より先に WAIT_OBJECT_0 + nCount になる (event.both)。入力が無ければシグナルの対象の位置 (event.only)。
- fWaitAll が TRUE なら、全ての対象がシグナルで、かつ新しい入力があるときだけ WAIT_OBJECT_0 (all.both)。片方だけなら期限切れ (all.signal・all.message)。
- 別のスレッドから送られて手続きへまだ渡していないメッセージは、待つ種類が QS_SENDMESSAGE を含めば WAIT_OBJECT_0 + nCount で、PeekMessageA が手続きへ渡すまで続く (sent.first・sent.again・sent.peek)。QS_POSTMESSAGE だけの sent.postonly も同じ答えなのは、前の all.message の残した合図のため (「全てを待つ MsgWaitForMultipleObjects」の節)。
- Inno Setup の起動役の待つ種類 0xFF (QS_ALLINPUT から QS_ALLPOSTMESSAGE と QS_RAWINPUT を除く) でも、投函・覗いた後・タイマは QS_ALLINPUT と同じ (ff.*)。KillTimer はまだ取り出していない WM_TIMER も消す (ff.timer の後の drain に WM_TIMER が無い)。
- タイマの期限が来ると WAIT_OBJECT_0 + nCount (timer.fire)。NULL のハンドルは ERROR_INVALID_HANDLE で WAIT_FAILED。他は最後のエラーを変えない。
- 測っていないもの (sake は断る): mutex。他の待つ種類・選び方のある取り出しの後の印・描き直しの印は「列の状態の印」(guest/queuestat・inputstate・inputscan.golden)。
- 1 回目の版 (送り手のスレッドの準備を待たずに 5 秒待つ) は、スレッドを作った直後に新しい入力の無いまま 1 で解けた。golden は、送り手が準備の合図を立ててから 200 ミリ秒置いて待つ。

## RegisterDeviceNotificationW (guest/rawinput.golden・guest/frompt.golden、808、2026-12-22、体験版 35b2)

- 受け手のウィンドウと、絞り込みの大きさ (dbch_size) は確かめない。種類 (dbch_devicetype) が 0 から 4 なら ERROR_INVALID_DATA。
- 旗の下の 2 ビットが 3 なら ERROR_INVALID_FLAGS。2 は同じ入れ物でも走らせるたびに成功か 0x42A に変わる (拒む)。NULL の絞り込みは ERROR_INVALID_PARAMETER。
- 成功は、登録ごとに違うハンドルを返して最後のエラーを 0 にする。

sake の機械の装置は起動の後に変わらないので、登録への WM_DEVICECHANGE は出ない。

## RegisterTouchWindow (guest/rawinput.golden、808、2026-12-22、体験版 35b2)

旗はウィンドウに残り、登録し直すと置き換わる。登録していない
ウィンドウの IsTouchWindow は FALSE で旗に触れず、UnregisterTouchWindow は TRUE。知らない旗は ERROR_INVALID_FLAGS、無い
ウィンドウは ERROR_INVALID_WINDOW_HANDLE。成功は最後のエラーを変えない。

## RichEdit 1.0 (riched32) のコントロール (guest/richedit.golden、808、2026-12-20)

- riched32.dll を読み込む前の GetClassInfoExA(NULL, "RichEdit") は ERROR_CLASS_DOES_NOT_EXIST で 0。読み込んだ後は RICHEDIT と RichEdit20A が在り (名前は大文字と小文字を区別しない)、様式 0x4088・追加のバイト 4・背景 6 (COLOR_WINDOW + 1)・アイコンとカーソルと小さなアイコンは 0、照会した名前のポインタをそのまま返す。RICHEDIT50W は無い (msftedit は読み込まれない)。
- 見えないダイアログの WM_INITDIALOG の中で CreateWindowExA("RichEdit", "", 0x50a10844, ...) は作れるが、最後のエラーを ERROR_ACCESS_DENIED にし、ダイアログへ WM_PARENTNOTIFY を一つ送る。様式は WS_VSCROLL を外した 0x50810844、拡張の様式は WS_EX_CLIENTEDGE、長方形はダイアログの縁の分だけ内に入る。WM_GETFONT は 0、EM_GETLIMITTEXT は 0x7FFF。
- RICHEDIT への WM_SETFONT は 1 を返して最後のエラーを ERROR_INVALID_HANDLE にし、後の WM_GETFONT は 0 のまま。EM_EXLIMITTEXT(0, 0x400000) は 0 を返し、上限を替える。
- 見えないダイアログの中の WS_VISIBLE のコントロールの ShowWindow(SW_HIDE) は 0x18、SetWindowPos(..., SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER) で同じ親の子の次へ移すのは TRUE、テンプレートから作った Edit の DestroyWindow は TRUE。どれも最後のエラーを変えず、ダイアログには何も送らない。

## SPI_GETANIMATION の uiParam と cbSize (guest/spianim.golden、808、2026-12-21、体験版 c02c)

- cbSize 8 と uiParam 8 だけ ANIMATIONINFO を書いて TRUE (iMinAnimate は PC の視覚効果の設定で違う: 808 は 1、CI は 0。ゲストは書いたかだけを書く)。
- cbSize 8 で uiParam が 0・1・4・16 (Delphi の VCL は 0) なら iMinAnimate を 0 にして FALSE。cbSize 0・4・16 と出力先 NULL は何も書かずに FALSE。どれも最後のエラーを変えない (先に GetSystemMetrics を呼んで一度だけの準備を済ませた後。準備がまだなら最初の呼び出しは 0 にする)。

## SendNotifyMessageA・InSendMessageEx (guest/notify.golden、808、2026-12-21、体験版 c02c)

- 同じスレッドのウィンドウへ: SendNotifyMessageA の中で手続きをその場で呼ぶ (InSendMessage 0、InSendMessageEx 0、入りの最後のエラーは呼ぶ前のまま)。答えは手続きの値 (77) でなく TRUE、最後のエラーを変えない。
- 別のスレッドから: 待たずに TRUE、最後のエラーを変えない。受け手の次の PeekMessageA の中で、後から投函したメッセージより先に手続きへ渡る (InSendMessage 1、InSendMessageEx 2 = ISMEX_NOTIFY、入りの最後のエラー 0)。投函したメッセージを DispatchMessageA で渡すと両方 0。
- 3 回とも同じ (sha256 F44B9536…、618 バイト)。

## SetKeyboardState (guest/kbstate.golden、808、2026-12-21、体験版 113f)

- 各バイトの 0x80 と 0x01 だけが残り、GetKeyboardState と GetKeyState の両方が答える。スレッドごと。最後のエラーは変えない。

## SetMenuItemInfoA の名前・印・サブメニュー (guest/menuinfo.golden、2026-12-22、日本語版 Windows 808、体験版 a3fd)

- MIIM_TYPE は名前だけを変え、印はそのまま。MIIM_TYPE | MIIM_STATE は両方。fState の 1・2・8 は一つずつ独りに変わる。どれも最後のエラーを変えず、メッセージを送らない。
- MIIM_SUBMENU は番号の項目にサブメニューをつなぐ。GetMenuItemID は 0xffffffff になるが番号は残り、番号でも GetMenuState・SetMenuItemInfoA が見つける。hSubMenu が NULL なら外れて番号と印は元のまま、前のサブメニューは壊れる。別のものにつなぎ直しても前のものは壊れ、同じものなら壊れない。メニューでないものは ERROR_INVALID_PARAMETER で変えない。
- 番号で探すとき、つないだ項目そのものは、同じメニューの後の項目に見つからないときだけ見つかり、並べば最後のもの。入れ子の中で見つかったつないだ項目は、上のメニューの後の項目より先。
- 区切りは、印を 0 にしても灰色で選べない (MF_CHECKED は付く)。名前を付けると同じ番号の普通の項目になり、印は残る。サブメニューをつなぐと区切りでなくなり、外せば区切りに戻る。

## SetWindowPos の SWP_HIDEWINDOW で見えるポップアップを隠す (guest/swphide.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- showagain と同じに見せた前面でない活性のポップアップへ SetWindowPos(NULL, 0, 0, 0, 0, 0x97): WM_WINDOWPOSCHANGING (旗 0x97、after NULL)・WM_WINDOWPOSCHANGED (今の位置、大きさ 0、旗 0x20001897) だけ。TRUE、最後のエラーは変えない (手続きに入るときも 1234)。隠れた後もフォーカスはそのまま、前面にはならない。
- 隠れた後の 2 度目は WM_WINDOWPOSCHANGING だけで TRUE。隠れた活性のウィンドウを壊すと WM_UAHDESTROYWINDOW・WM_IME_SETCONTEXT(0)・WM_DESTROY・WM_NCDESTROY だけ (隠す段は無い)。
- 808 の出力 (sha256 E95D48C9…、4411 バイト) を CI の形 (WM_IME_NOTIFY の行・WM_SETFOCUS の入りのエラー 0) に直したものが golden。windows-2025 の差分は showagain と同じ形。

## ShutdownBlockReasonCreate・Destroy (guest/shutblock.golden、808、2026-12-21、体験版 c02c)

- 隠れた親の無い STATIC で: Create は理由を持っていても TRUE。Destroy は理由があれば TRUE、無ければ FALSE と ERROR_INVALID_PARAMETER (87)。
- NULL と壊したウィンドウ: どちらも FALSE と ERROR_INVALID_WINDOW_HANDLE (1400)。TRUE の時は最後のエラーを変えない。3 回とも同じ (sha256 D3978FF7…、520 バイト)。
- 測っていない: NULL・空・256 語以上の理由、別のスレッドのウィンドウ (sake は `Unsupported`)。

## ValidateRect・GetUpdateRect (guest/rawinput.golden、808、2026-12-22、体験版 35b2)

隠れたウィンドウでも更新の領域が無くても TRUE で、最後の
エラーは変えない。GetUpdateRect は更新の領域を囲む矩形を書いて TRUE、無ければ 0 の矩形を書いて FALSE。無いウィンドウの
ValidateRect は ERROR_INVALID_WINDOW_HANDLE。

## W 版のウィンドウ・CS_CLASSDC の DC・WindowFromDC・隠れたウィンドウの SetWindowPos (guest/widewin・classdc・loadiconw.golden、CI の Windows と 808、2026-12-21、体験版 9e38)

- LoadIconW・LoadCursorW は名前の読み方だけが LoadIconA・LoadCursorA と違う。番号・無い番号・無い名前の答えと最後のエラーは同じ。
- W で登録したクラスのウィンドウは IsWindowUnicode が 1。題名は UTF-16 のまま覚える。GetWindowTextW の負の大きさは符号の無い数として全て写し、GetWindowTextA の負の大きさは終わりの 0 だけを書く。
- 親の無いウィンドウの様式は、作るときも SetWindowLong(GWL_STYLE) でも WS_CLIPSIBLINGS が付く。
- CS_CLASSDC の DC はクラスに一つで、GetDC の度に描く先がそのウィンドウへ変わる。ReleaseDC は 1 を返すが DC も選んだ物も残る。描く先のウィンドウを壊しても DC は残り、描ける範囲は空になる。
- ウィンドウの DC の描ける範囲は、呼ぶ時のクライアントの範囲。隠れたウィンドウと大きさ 0 のウィンドウは空。
- WindowFromDC はウィンドウの DC なら描く先のウィンドウ、GetDC(NULL) の DC ならデスクトップのウィンドウ、メモリの DC と NULL なら 0。最後のエラーは変えない。
- 隠れた、クライアントの空の、題名のある重なるウィンドウへの SetWindowPos (SWP_FRAMECHANGED|SWP_NOZORDER) は、WM_WINDOWPOSCHANGING 0x24、WM_NCCALCSIZE 0x182C、WM_WINDOWPOSCHANGED 0x2C を送る。
- 他のプロセスが前面にあるときの ShowWindow は WM_NCACTIVATE が 0 で、前面のウィンドウは変わらない (CI の Windows)。808 では 1 になり、前面になる。

## WINNLSEnableIME (guest/winnls.golden・winnls.ja-golden、CI と 808、2026-12-21、体験版 4025)

- 1252 の Windows (CI) は、どの引数でも FALSE と ERROR_CALL_NOT_IMPLEMENTED (120) で何も送らない。
- 932 の Windows (808) は前の状態 (スレッドの初めは TRUE) を返す。状態が変わらなければ何も送らず最後のエラーも変えない。変わるなら、フォーカスのあるウィンドウ (指すか NULL) へ WM_IME_SETCONTEXT を 0・1 の順に送り、最後のエラーは 0。ウィンドウの無いスレッドの NULL は何も送らず、最後のエラーも変えない。
- フォーカスの無いウィンドウを指しても、そのウィンドウへ同じ 0・1 が届く (他のウィンドウにフォーカスがあっても)。無いウィンドウと、フォーカスの無いスレッドの NULL は、状態だけが変わって最後のエラーは 0。フォーカスを得る前にプロセスで初めて送ったときだけ、最後のエラーは 6 (guest/imewnd.ja-golden、808)。
- 切ったままでも、ウィンドウの破棄と次のウィンドウのフォーカスは、入っているときと同じ WM_IME_SETCONTEXT を送る。

## WM_SETCURSOR の既定の処理 (guest/setcurdef・classcursor.golden、808、2026-12-22、体験版 b502)

- 子のウィンドウは、先に親へ同じ引数の WM_SETCURSOR を送る。尋ねるウィンドウ (wParam) が NULL なら何もせず 0。最後のエラーはどれも変えない。
- 大きさを変える当たり (HTLEFT から HTBOTTOMRIGHT) は、枠の無いウィンドウと大きさを変える枠のあるウィンドウなら向きの矢印にして 1。題名の欄だけのウィンドウなら IDC_ARROW で 0。
- マウスのメッセージ (lParam の上位) のある HTCLIENT は、クラスのカーソルがあればそれにして 0、無ければ替えずに 0。他は全て IDC_ARROW にして 0。

## WM_SYSCOMMAND の既定の処理 (guest/sysclose.golden、CI、2026-12-22)

- SC_CLOSE は、システムメニューの無いウィンドウ・システムメニューの項目を灰色にした後や消した後でも WM_CLOSE (0, 0) を送って 0。CS_NOCLOSE のクラスのウィンドウでも同じ (同じ日の CI の実行 1 回。sake はこの様式のクラスを拒むので golden には無い)。
  下位の 4 ビットは見ないが、上位の語のある番号 (0x1F060) は何もしない。
- 止まっているウィンドウと、マウスを捕まえたウィンドウのある間 (他のウィンドウでも) は何も送らない。

## 持ち続ける DC と後から変わる子 (guest/dcclip.golden、CI の Windows、2026-12-25)

WS_CLIPCHILDREN の親の DC を子を作る前に GetDC して持ち続けても、子を見せる・動かす・隠す・壊す度に、その時に新しく得た DC と同じ
答え (GetClipBox と PtVisible) になる。CS_OWNDC のクラスでも、そうでないクラスでも同じ。DC の描ける範囲は作った時のものではなく、
描く時の子の場所で決まる。SkiFree 16bit は、この DC で描く滑走の絵が成績の小窓を避けることに頼る。

## WS_VISIBLE で作るポップアップ (guest/createvis.golden、808 と CI の Windows、2026-12-21、体験版 c02c)

- Delphi の TApplication と同じ様式 0x94CA0000 (WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX)、位置 (512, 384)、大きさ 0: 作る列 (WM_NCCREATE・WM_NCCALCSIZE・WM_CREATE・WM_SIZE・WM_MOVE) の後に、隠れて作ってから ShowWindow(SW_SHOW) を呼ぶのと同じ列 (WM_SHOWWINDOW から WM_WINDOWPOSCHANGED まで。大きさの無いポップアップの SW_SHOWDEFAULT とも同じ) を CreateWindowExA の中で送る。最後のエラーは 0 のまま返る。
- 作った後は見え、入力の焦点を持つが前面のウィンドウではない (前面のアプリの後ろに出る)。WM_DWMNCRENDERINGCHANGED (1) が一つ投函されている。
- 808 (日本語の IME) は WM_IME_SETCONTEXT の中で WM_IME_NOTIFY を送らず、WM_SETFOCUS に入るときの最後のエラーが 2。golden は CI の形 (WM_IME_NOTIFY があり、エラー 0)、windows-2025 は WM_IME_NOTIFY が無い (guest/windows-2025/createvis.diff)。

## WaitMessage (guest/waitmsg.golden、808、2026-12-21、3 回同じ、体験版 7766)

- いつも TRUE を返し、最後のエラーは変えない。解ける時は、対象の無い MsgWaitForMultipleObjects(QS_ALLINPUT、INFINITE) と同じ: 投函が残っていれば
  続けて呼んでも戻り (post.again)、取り除かない PeekMessageA の後は次の投函まで待つ (post.peeked)。
- 別のスレッドから送られたメッセージで戻るが、手続きは呼ばない。次の PeekMessageA の中で呼ばれる (sent)。PostQuitMessage でも戻る (quit.new)。
- タイマの期限で戻る (timer.fire)。その後の KillTimer は、まだ取り出していない WM_TIMER も消す。

## WindowFromPoint (guest/frompt.golden、808、2026-12-22、体験版 35b2)

- 点の下の、見えて使えるウィンドウを前から、子を親より先に探す。隠れた子と使えない子は飛ばす。
- 見つけたウィンドウが呼んだスレッドのものなら、画面の点を lParam にした WM_NCHITTEST を送る。答えが HTTRANSPARENT なら次の
  ウィンドウへ移り、他の答え (HTNOWHERE・HTERROR も) ならそのウィンドウを返す。別のスレッドのウィンドウには何も送らずに返す。
- 最後のエラーは変えない。

## wsprintfA・wsprintfW・wvsprintfA の書式の全体 (guest/printfint.golden・printfend.golden・printfset.ja-golden、808、2026-12-22、体験版 0b71)

- 順は `%`、`-` と `#` (順は問わない)、`0`、幅、`.` 精度、大きさ、種類。`0` の後の `-` や `#`、`+`・空白・`*` は書式でない文字で、読んだ印と幅を捨ててその文字だけを書く。
- 幅と精度は 32 ビットで回り込む。`.` だけなら精度 0、`.4294967295` (-1) は精度なしと同じ。整数の精度は足りない桁を 0 で埋め、精度があると印の `0` は効かない。
- `#` の `0x`・`0X` は幅に数えない (`%#7x` は 9 文字)。値 0 にも付き、`%d` と `%u` では効かない。`-` と `0` を並べると右に 0 を足す。
- `%hd` は下の 16 ビットを符号付きで読むが、`%hu`・`%hx` は 32 ビットのまま。`t` は A 版の `%d` では `h` と同じ。`l`・`w`・`I`・`I32` は 32 ビット。
- `%I64d`・`%I64i`・`%I64u`・`%I64x`・`%I64X` だけが引数を二つ読む。`%p` は 32 ビットの大文字の 16 進で、精度が無ければ 8 桁。
- `%c`・`%s` は関数の文字種、`%C`・`%S` は違う方、`h` はバイト、`l`・`w`・`I` は UTF-16、`%tC`・`%tS` は UTF-16。違う文字種は ANSI のコードページで変え、無い文字は `?`。932 の先行バイト一つだけの `%hc` を W 版で書くと 0。
- 文字列の精度は書く単位の数 (A 版ではバイトの数で、二バイトの文字を途中で切る)。文字列は精度があっても終わりの 0 まで読む (終わりの 0 の無い列は 0xC0000005)。
- 出力は 1024 文字まで。整数が入りきらないと、逆順に作りかけた数字が残る。文字種を変える文字列は、残りに入りきらないと一文字も書かず、その前までの数を返す。

## wsprintfW (guest/wsprintfw.golden、808、2026-12-21、体験版 9e38)

- 幅・精度・符号・0 埋め・16 進・知らない書式の文字の扱いは wsprintfA と同じで、数えるのは UTF-16 の単位。%c は 16 ビットの一単位、%s は UTF-16 の列。
- 最後のエラーを変えず、書いた列の終わりの 0 より後ろに触れない。プロセスで最初の user32 の呼び出しでも GetSystemMetrics の一度だけの準備を済ませない (後の GetSystemMetrics が最後のエラーを 0 にする)。

## wvsprintfA (guest/wvsprintf.golden、808、2026-12-21、体験版 0b71)

- 書式は wsprintfA と同じで、引数を渡した番地から 4 バイトずつ読む。最後のエラーは変えない。

## アイコンを描く DrawIconEx (guest/seldir.golden、808、2026-12-22、体験版 c02c)

- 画面と互換の 40x40 のビットマップへ描く。DI_NORMAL は (元の色 AND 一つ目の面) XOR 二つ目の面、DI_MASK は一つ目の面を、DI_IMAGE は二つ目の面を白黒で写す。面の外は切る。幅と高さの 0 は 32 と同じ。答えは TRUE で最後のエラーは変わらない。
- NULL の DC は 0 と 6 (アイコンが壊れていても)、NULL と壊したアイコンは 0 と 0x57A で何も描かない。

## アクセラレータの合い方と知らせ (guest/accelkeys.golden・accelansi.golden・accelinit.golden、CI と 808、2026-12-22、masu からの移植)

- 引数の確かめの順は、メッセージの種類、NULL のウィンドウ、無いウィンドウ (1400)、表 (1403)。
- 仮想キーの行は Shift・Ctrl・Alt の全てを比べ、文字の行は Alt だけを FALT と比べる。CapsLock と左右の Shift の片方だけの状態は見ない。
- TranslateAcceleratorA は wParam の下位の二バイトを文字の列として読む。日本語版の WM_CHAR は上位のバイトが 0 でなければ上位から読み、WM_SYSCHAR は
  いつも下位から読む。日本語版の WM_CHAR だけは最上位のビットが立つとどの行とも合わない。先頭のバイトに合わない次のバイトは U+30FB。
- 番号 0 はメニューに番号 0 の区切りがあっても探さない。ウィンドウのメニューを先に、次にシステムメニューを探す。
- 選べるかは項目と最上段の項目だけで決まり、間のポップアップの灰色は見ない。
- WM_INITMENU を送る前に覚えるのは最上段の位置で、送った後のメニューの同じ位置の項目がポップアップなら WM_INITMENUPOPUP を送る。
  番号の項目が消えていても WM_COMMAND は送り、WM_COMMAND を送る直前に番号の項目が無ければ WM_UNINITMENUPOPUP を送らない。
- GetSystemMenu を呼んでいないウィンドウは、どれも同じシステムメニューを使う。GetSystemMenu はそのウィンドウだけの別のメニューを作る。
- どの関数もプロセスで最初の GetSystemMetrics の準備をしない (guest/onceaccel.golden)。

## アクセラレータの表 (guest/accelmake.golden・accelmake.ja-golden・bestfit.golden、CI と 808、2026-12-22、masu からの移植)

- 作る関数が残す fVirt は下位の 7 ビットで、次の詰め物のバイトは 0 になる。W の負の数は NULL と 87 で、A の負の数は行を読む途中で落ちる。
  読めない行は A が access violation、W が NULL (最後のエラーは変わらない)。
- A で作る文字の行のキーは下位のバイトだけを読む。日本語版では先頭のバイトは 0、A0 は F8F0、FD から FF は F8F1 から F8F3 になる。
- A で写す文字の行のキーは、一バイトの文字なら下位のバイトだけが替わり、UTF-16 の上位のバイトがそのまま残る。1252 は似た文字
  (guest/bestfit.golden の 580 個) に替え、無ければ `?`。
- 入れ物が NULL の写す関数は、数が負でも行の数を返す。
- 資源の表の DestroyAcceleratorTable は、読んだ回数に達するまで FALSE を返して最後のエラーを変えない。

## アプリが行を描く見える一覧 (guest/wizlist.ja-golden、808、2026-12-22、体験版 c02c)

- LISTBOX を受け継いだ欄 (様式 0x44310161) へ行を足すと、親へ WM_MEASUREITEM を送って高さを尋ねる。消すと WM_DELETEITEM を送る。描くときは、見える行ごとに WM_DRAWITEM を送る。
- フォーカスと選びが替わると、前の行と次の行だけを、WM_PAINT を待たずに描き直させる。

## インストール中のページ (guest/wizrun.ja-golden、808、2026-12-22、体験版 c02c)

- 見える親の中の隠れたボタンへの BM_SETSTYLE は、様式を替えて 0 を返し、描かない。WM_SETTEXT は最後のエラーを 0 にする。
- COMBOBOX を受け継いだ欄 (様式 0x44210243、CBS_DROPDOWNLIST) は、作るときに開く一覧のウィンドウを別に作り、自分の高さを書体の高さに 8 を足した値に直す。WM_SETFONT の後もそうする。空の一覧の CB_GETCURSEL・CB_SETCURSEL・CB_LIMITTEXT は -1 (CB_ERR)。
- COMBOBOX を受け継いだ欄の大きさを替えると、WM_WINDOWPOSCHANGING の後の旗に SWP_NOCOPYBITS が付く。同じ様式 (0xB) のクラスでも、EDIT を受け継いだ欄 (guest/wizmemo.ja-golden) には付かない。
- 空の文字の STATIC は、描くときに WM_GETTEXTLENGTH だけを尋ねて文字は尋ねない。文字を空に替えても最後のエラーは変わらず、空でない文字に替えると 0 になる。

## ウィンドウのアイコンと CreateIcon・DestroyIcon (guest/seticon・iconown・wizform.golden、808、2026-12-22、3 回同じ、体験版 c02c)

- WM_SETICON は種類 (ICON_SMALL・ICON_BIG) ごとの前のアイコンを返す。小さいアイコンを置いていないウィンドウの大きいアイコンが替わると、大きいアイコンから小さいアイコンを作り、WM_GETICON は ICON_SMALL2 だけがそれを答える。
- 作るときの最後のエラーは、標準のアイコンが 6、資源のアイコンが 0、CreateIcon のアイコンは変えない。アイコンでない値と壊したアイコンからは作らず、変えない。同じ大きいアイコンの置き直しは作り直さない。
- 枠の変化が送る WM_GETICON は、WM_SETICON の後にもう一度送られ、0 でない答えで止まる。
- CreateIcon は幅か高さが 0 なら 0x57、負の幅 (-16) は最後のエラーを変えずに NULL。DestroyIcon は作ったアイコンに TRUE、壊したものとでたらめな値に FALSE と 0x57A。
- CreateIcon はプロセスで最初の GetSystemMetrics の準備を共にしない (guest/oncecreateicon.golden)。

## ウィンドウのタイマの番号 0 (guest/timerzero.golden、808、2026-12-21)

- SetTimer(ウィンドウ, 0, ..) は成功して 1 を返す (番号 7 なら 7)。タイマは番号 0 のまま置かれ、WM_TIMER の wParam は 0、lParam は TIMERPROC (無ければ 0)、hwnd はそのウィンドウ。
- 番号 0 で 2 度置くと置き直し (どちらも 1、期限の後の WM_TIMER は一つ)。KillTimer(ウィンドウ, 0) は 1 度目 TRUE、2 度目 FALSE。どれも最後のエラーを変えない。

## ウィンドウの木と問い合わせ (guest/wintree・winpoint・realpoint・dlgpoint・wininfo・infostyle・guiinfo・threadinfo・lastpopup・hungwin・childstyle.golden、CI の Windows、2026-12-22)

- GetAncestor の GA_ROOTOWNER は WS_POPUP の持ち主だけを辿り、重なるウィンドウの持ち主へは進まない。GetLastActivePopup の覚える一番上は、重なるウィンドウの持ち主も辿る。
- EnumChildWindows は子孫を親が先の深さ優先で渡し、終われば最後の呼び返しの答えを返す。親が NULL なら最上位のウィンドウだけ、デスクトップなら最上位のウィンドウごとにその子孫も渡す。
- ChildWindowFromPoint は子へ何も送らず、HTTRANSPARENT を返す子も答える。RealChildWindowFromPoint だけが枠のボタン (BS_GROUPBOX) を後回しにし、重なれば Z 順の一番下のものを答える。同じ様式のゲストのクラスは後回しにしない。
- GetWindowInfo は cbSize が違っても全ての欄を書き、最後のエラーだけを ERROR_INVALID_PARAMETER にする。wCreatorVersion は版 4.0 の実行ファイルでも 0x0500。
- 見えるウィンドウの dwExStyle には 0x800 が、最上位なら 0x20000000 も足される。
- GetGUIThreadInfo の挿入点の長方形は、作り直しても前の位置から始まり、0 の幅と高さは 1。
- 最後に活性だった持たれるウィンドウは、隠れても変わらず、壊れればその持ち主に替わる。
- IsHungAppWindow は、列を最後に読んでから 5 秒を過ぎたかだけで決まる。隠れたウィンドウでも、メッセージが残っていなくても TRUE になる。SendMessageA・PostMessageA・DefWindowProcA は読んだことにならない。
- GetGUIThreadInfo は、メッセージの列をまだ持たない別のスレッドなら ERROR_INVALID_PARAMETER (guest/threadinfo.golden の other.plain)。
- SetWindowWord の GWL_STYLE は様式の下の語を替え、WM_STYLECHANGING も WM_STYLECHANGED も送らない。GetWindowWord の GWL_STYLE と、両方の GWL_EXSTYLE・GWL_ID は ERROR_INVALID_INDEX (guest/styleword.golden)。
- デスクトップ (guest/deskinfo.golden): GetWindowInfo の拡張の様式は 0xE0000800、クラスは #32769 (アトム 0x8001)、語は 0 で書き換えは ERROR_ACCESS_DENIED、GetAncestor は全て NULL、IsHungAppWindow は FALSE、GetLastActivePopup は自分。
- 子の作成と破棄の WM_PARENTNOTIFY は直の親だけに届く (親の手続きが DefWindowProcA へ渡しても、その親へは届かない)。WS_EX_NOPARENTNOTIFY の子は知らせない。

## カーソルの表示の数・隠れたウィンドウの MoveWindow・メニューの無いウィンドウの ShowWindow (guest/showcursor.golden・movewin.golden・showplain.golden、808、2026-12-20)

- ShowCursor の表示の数は 808 では -1 から始まる (最初の ShowCursor(FALSE) は -2)。CI の Windows は 0 から (マウスの有無で変わる)。ゲストは最初の数からの差だけを比べる。bShow で 1 ずつ増減し、新しい数を返す。最後のエラーは変えない。
- 題名の欄のある親の無いウィンドウは、隠れたままでも CreateWindowExA の直後に WM_DWMNCRENDERINGCHANGED (wParam 1) を取り出せる (見せたときや動かしたときではない)。
- 隠れた重なるウィンドウ (0x02CA0000) の MoveWindow(TRUE): WM_WINDOWPOSCHANGING (旗 0x14、後ろの窓 NULL) の既定の処理が WM_GETMINMAXINFO を送る。長方形が今と同じなら、それで終えて TRUE (最後のエラーは変えない)。違えば WM_NCCALCSIZE (wParam 1、WINDOWPOS の旗 0x181C、後ろの窓 NULL)、WM_WINDOWPOSCHANGED (旗 0x1C。既定の処理が WM_MOVE と WM_SIZE をこの順に送る) を送る。最初の MoveWindow はその後で WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) を送り、プロセスで最初ならその前に最後のエラーを 0 にする。2 度目に違う長方形へ動かすときは WM_GETICON を送らず、最後のエラーも変えない。
- メニューの行の無い、WM_SIZE と WM_MOVE をまだ送っていない枠つきの隠れたウィンドウへの ShowWindow(SW_SHOWDEFAULT) は、メニューの行のあるウィンドウ (guest/showframed.golden) と同じ列から WM_UAHINITMENU を除いたもの。WM_NCACTIVATE の既定の処理が WM_GETICON を三つ送る (ウィンドウで最初の尋ね)。答えは 0、最後のエラーは 0。
- 808 の IME の振る舞い (WM_IME_SETCONTEXT が WM_IME_NOTIFY を送らず、WM_SETFOCUS・WM_NCPAINT・WM_ERASEBKGND で最後のエラーが 2) は CI の Windows と違うので、golden は CI の振る舞い (他の golden と同じ) に合わせた。
- MoveWindow(0x1234, ..) は 808 の他のプロセスのウィンドウを指したかもしれない (Windows は HWND の下の 16 ビットで引く) ので golden に入れていない。

## クラスのアイコン (guest/iconclass.golden、808、2026-12-22、3 回同じ (sha256 aafd9446…、25229 バイト)、体験版 c02c)

- 小さいアイコンを渡さなかったクラスは、最初のウィンドウ (重なるウィンドウもポップアップも) を作るときに一度だけ小さいアイコンを作る。最後のエラーは WM_SETICON と同じ (標準の七つは 6、資源は 0、CreateIcon は変えない)。二つ目からのウィンドウと、hIconSm を渡したクラスは変えない。
- 登録の後、ウィンドウを作る前に壊したアイコン (DestroyIcon は 0、最後のエラーは変えない) のクラスは、どのウィンドウも 0x57A で始まる。小さいアイコンを作った後に壊した (同じく 0) クラスは変わらず作れ、その後の二度目の DestroyIcon は 1。
- 壊したアイコンと 0x1234 の hIcon の RegisterClassExA は 0 と 0x57。
- SetClassLongA(GCL_HICON) はその場で小さいアイコンを作り直す (標準は 6、資源は 0、CreateIcon と NULL は変えない)。同じアイコンは変えない。後のウィンドウは作り直さない。

## クラスのメニュー (guest/classmenu.golden は CI の Windows、guest/popmenu.golden、guest/classnomenu.golden は 808、2026-12-20)

- RegisterClassExA・RegisterClassA の lpszMenuName (資源の番号か名前) を覚え、メニューを渡さない CreateWindowExA は、クラスのモジュールのその資源のメニューを持つ (重なるウィンドウもポップアップも)。
- モジュールにその資源が無ければ、登録も作成も成功し、GetMenu は NULL。ASCII の名前・Shift_JIS の名前・番号 (7) のどれでも同じ。作る間のメッセージはメニューの無いウィンドウと同じで、スレッドの最初のウィンドウの作成の後の最後のエラーは 0。
- メニューを持つポップアップの WM_NCCALCSIZE は、題名の欄があれば WM_UAHINITMENU と項目ごとの WM_UAHMEASUREMENUITEM を送り、題名の欄が無ければ WM_UAHINITMENU だけを送る。どちらもクライアントはメニューの行の分だけ縮む。

## クラスの値と追加のバイト (guest/classlong・classicon.golden、CI の windows-2025、2026-12-22)

- 0 以上の番号は cbClsExtra の追加のバイトの位置。GetClassLong・SetClassLong は 4 バイト、GetClassWord・SetClassWord は 2 バイトが収まれば、端数の位置でも読み書きする。外は ERROR_INVALID_INDEX で 0。登録した直後は 0 で、消して登録し直しても 0。
- -34 から -1 のうち名前の無い番号は、読むとアトム、書くと ERROR_INVALID_INDEX。-35 以下は読むのも ERROR_INVALID_INDEX。-2・-6・-27 は Windows の内部の値で、意味が分からないので断る。
- GCL_CBCLSEXTRA と GCW_ATOM への SetClassLong は ERROR_INVALID_PARAMETER。16 ビットの関数の負の番号は、GetClassWord の GCW_ATOM だけが読めて、他は ERROR_INVALID_INDEX。
- 他の値は前の値を返して替わり、最後のエラーは変わらない。替えた手続きと cbWndExtra は、既に在るウィンドウには効かず、後に作るウィンドウに効く。替えたモジュールで GetClassInfoA が見つけ、前のモジュールでは ERROR_CLASS_DOES_NOT_EXIST。
- cbClsExtra は 65536 まで登録できた。負なら ERROR_INVALID_PARAMETER で登録しない。
- デスクトップは読めて (様式 8、背景 2、IDC_ARROW、アトム 0x8001、アイコン・メニュー・追加のバイト数は 0)、書くと ERROR_ACCESS_DENIED で 0。
- クラスに小さいアイコンが無ければ、資源の大きいアイコンから、クラスの最初のウィンドウで作り、最後のエラーが 0 になる。題名の欄の無いポップアップでも、子のウィンドウでも同じ。Windows の共有のアイコン (IDI_APPLICATION・IDI_WARNING) のクラスは、最初のウィンドウが子でも ERROR_INVALID_HANDLE になる。
- 小さいアイコンを渡していないクラスは、大きいアイコンを別のものに替えたときと、GCL_HICONSM に NULL を書いたときに作り直す。最後のエラーは、資源のアイコンなら 0、Windows の共有のアイコンなら ERROR_INVALID_HANDLE。同じアイコンか NULL を書いたとき、小さいアイコンを渡してあるときは変わらない。GCL_HICONSM を替えると、前に渡した小さいアイコン (作ったものなら 0) を返す。

## クラスの小さいアイコンと最後のエラー (guest/ownerr.golden、808、2026-12-21、体験版 47d8)

- 題名の欄のあるポップアップの作成で最初のメッセージ (WM_NCCREATE) に入る最後のエラーは、hIconSm を渡さず hIcon が資源のアイコンのクラスの、最初のウィンドウだけが 0。壊してから同じクラスで作る二つ目は呼ぶ前の値のまま。
- CS_OWNDC・WS_EX_APPWINDOW・カーソルは最後のエラーを変えない。

## クラスの様式の読み書き (guest/classstyle.golden、808、2026-12-21、体験版 0b71)

- GetClassLongA(GCL_STYLE) は登録した様式。SetClassLongA(GCL_STYLE) は前の様式を返し、同じクラスの他のウィンドウと GetClassInfoA にすぐ見える。どちらも最後のエラーを変えない。CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS の組だけを測った。

## クラスはプロセスごと・OemToCharA と CharLowerA の最初の準備 (guest/childclass・oncecharlower・onceoemtochar.golden、808、2026-12-21)

- 親が RegisterClassA で登録したクラスを、子のプロセスの GetClassInfoA (同じ実行ファイル、同じ hInstance 0x400000) は見つけず、FALSE と ERROR_CLASS_DOES_NOT_EXIST (1411)。sake はクラスの表 (システムのクラスの手続きの入口も) をプロセスごとに持つ (体験版 c02c の起こし直した trial.exe が親の無い STATIC の手続きを差し替える)。
- 子が作る親の無い STATIC の手続きを SetWindowLongA(GWL_WNDPROC) で差し替えると前の手続きは 0 でなく、WM_SETTEXT は差し替えた手続きを通って TRUE、WM_GETTEXTLENGTH は 3。
- GetClassInfoA の答えはクラスのアトムで、登録のたびに違う (golden は 0 でないかだけ)。
- OemToCharA と CharLowerA は最後のエラーを変えず、プロセスで最初の GetSystemMetrics の準備を済ませない (後の AdjustWindowRectEx が最後のエラーを 0 にする)。

## クリップボード (guest/clipboard.golden・clipboard2.golden、CI の windows-2025、2026-12-21)

- 開いたスレッドだけが閉じる・空にする・置く・取る・数え上げる (他は 1418)。同じスレッドでも別の窓では開けない (5)。開いた窓を壊すか、開いたスレッドが終わると閉じる。
- 閉じるときに中身が変わっていて文字の形式 (CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT) が在れば、CF_LOCALE (無ければ)・無い文字の形式を番号の順に足す。閉じるまでは足した形式は見えない。通し番号は、空にする 1、置く 1、足した形式ごとに 1 進む。
- CF_LOCALE は入力の言語 (0x409)。CF_TEXT と CF_UNICODETEXT の間は CF_LOCALE のコードページ (0x411 なら 932、似た字への置き換えあり) で途中の 0 の後も変換する。CF_TEXT と CF_OEMTEXT の間は CF_LOCALE に依らず CharToOemA・OemToCharA と同じ写しで、最初の 0 で止まり残りは 0。CF_OEMTEXT から CF_UNICODETEXT は CF_TEXT を経る (U+2500 が '-' になる)。
- 作る元は、CF_UNICODETEXT を置いてあればそれが先 (CF_UNICODETEXT を作るときは CF_TEXT が先)。後から別の窓が足した形式を置き換えると、残りの足した形式も新しい元から作る。
- 置いた文字の最後の 1 バイト (CF_UNICODETEXT は 2 バイト) は 0 になる。5 バイトの CF_UNICODETEXT も最後の 2 バイトが 0。
- 置いた手は、閉じて開き直しても同じ手で返り、中身も生きている。空にするか同じ形式を置き直すと解放される (GlobalFlags は 0x8000 を返した。解放した手は使い回されるので golden には入れない)。足した文字の形式は取るたびに違う手、足した CF_LOCALE は一度取れば同じ手。
- 遅い描画: 取ると持ち主へ WM_RENDERFORMAT (足した形式なら元の形式の番号)。その中の SetClipboardData は通し番号を進めない。描かなければ NULL で最後のエラーは 0 (形式は残る)。持ち主を壊すと WM_DESTROY の前に WM_RENDERALLFORMATS (描いていない形式が無くても) を送り、描かれなかった形式と、元の無くなった足した文字の形式を外して (CF_LOCALE は残る) 通し番号を一つ進める。外したか、開いて変えていれば、開いたままで WM_DESTROY の前に見る窓と知らせる窓へ知らせ、開いていればその後で無い文字の形式を足す (知らせの形式の数は足す前)。閉じていれば、CF_TEXT を外して CF_UNICODETEXT が残っても足さない。持ち主でない窓が開いて変えたまま壊れると、知らせも形式も足さずに閉じる。
- 見る窓: SetClipboardViewer はすぐに WM_DRAWCLIPBOARD (wParam は持ち主) を送り、知らせる窓にも WM_CLIPBOARDUPDATE を投函する (NULL を渡しても投函する)。開いて変えた後に替えると、その後の CloseClipboard は知らせず、文字の形式も足さない。ChangeClipboardChain は頭でない窓なら頭へ WM_CHANGECBCHAIN を送り、その答え (DefWindowProcA は 0) を返す。壊した窓は鎖から外れる。
- 知らせる窓: WM_CLIPBOARDUPDATE の wParam は形式の数 (空にして閉じただけなら 0)。後に足した窓から投函する。
- GetClipboardFormatNameA の大きさ 0 と 1 は 122 で何も書かない。5 なら 4 字と 0。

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

## ゲストのクラスの子の中の子 (guest/nestchild・ctltwo・childlate.golden、808、2026-12-22、体験版 c02c)

- 子の中の子も、作成の列は子と同じ。作成と破棄の WM_PARENTNOTIFY は、測ったゲストのクラスではすぐ上の親だけに届いた。
- 見える親の中の隠れた子の SetWindowPos (旗 0x13) は、並びだけを替える。

## コントロールでないウィンドウの EnableWindow (guest/enabletop.golden、CI、2026-12-22)

- 止めるときは、もう止まっていても WM_CANCELMODE を送る。WM_CANCELMODE の間はまだ WS_DISABLED が替わっておらず、WM_ENABLE の前に替わる。
- 動いているウィンドウを動かしても何も送らない。子のウィンドウでも同じ。

## システムのクラスの手続きを受け継いだクラス (guest/richview・rtfja・rich20・rich20ja・stdctl・ctltwo.golden、808、2026-12-22、体験版 c02c)

Delphi の VCL は GetClassInfoA で得たクラスの手続きだけを替えて RegisterClassA で登録し、元の手続きを CallWindowProcA で呼ぶ。

- 要らない縦の棒を外すのは、RICHEDIT (riched32) は WM_NCCREATE の中、RichEdit20A (riched20) は WM_CREATE の中。
- WM_SETTEXT の後の EM_GETMODIFY は、RICHEDIT は -1、RichEdit20A は 0。RTF でない SF_RTF の後は、RICHEDIT は -1、RichEdit20A は前のまま。
- 一つだけの CR と LF を WM_GETTEXTLENGTH は、RICHEDIT は 1 バイト、RichEdit20A は CR LF の 2 バイトに数える。
- EM_STREAMIN の SF_TEXT は 0xFFE バイトずつ、呼び返しが 0 バイトを渡すまで呼ぶ。SF_RTF は 0xFFC バイトを一度呼び、RTF でなければ文書を空にして dwError を -16、戻りを 0 にする。
- 作ったばかりのボタンは、親へ WM_QUERYUISTATE を、自分へ WM_CHANGEUISTATE (UIS_INITIALIZE) を送る。

## コンボボックスの開くボタンの三角 (guest/comboface.golden、CI の Windows、2026-12-22、体験版 4907)

- 三角の位置はボタン (幅 17、高さはコンボボックスより 4 低い) の左上から数えて、高さ 16 は (5, 4)、17 は (6, 5)、19 は (6, 7) の幅 5 の 3 行、20 は (4, 6) の幅 7 の 4 行。
- 高さ 21 からは幅 7 の 4 行のまま、左から 5、上から 7 と、21 を超えた分の半分 (切り捨て) の和。21・23・24・25・27・28・29・32・35・37・41 で確かめた。
- 使えないコンボボックスの三角も同じ位置で、影を右下に 1 ずらして重ねる。
## システムのクラスの登録の中身と、引き継いだウィンドウ (guest/sysclass・qlieconf.golden、808、2026-12-22、体験版 b502)

- user32 のクラスはいつも在り、comctl32 のクラスは InitCommonControlsEx で種類を登録した後に在る。どのモジュール (NULL も) で問うても見つかり、WNDCLASSA のモジュールは問うたもの、名前は問うた番地。名前は大文字と小文字を区別しない。アイコン・メニュー・クラスの追加のバイトは無く、最後のエラーは変えない。
- 無い名前は 0 と ERROR_CLASS_DOES_NOT_EXIST (0x583) で、WNDCLASSA に触れない。

| クラス | 様式 | ウィンドウの追加 | カーソル | 背景 |
|---|---|---|---|---|
| SysTabControl32 | 0x400B | 4 | IDC_ARROW | 0x10 |
| msctls_trackbar32 | 0x4000 | 4 | IDC_ARROW | 0x10 |
| msctls_updown32 | 0x4003 | 4 | IDC_ARROW | 0x10 |
| Button・ComboBox | 0x8B | 8 | IDC_ARROW | 0 |
| Edit | 0x88 | 8 | IDC_IBEAM | 0 |
| ListBox・Static | 0x88 | 8 | IDC_ARROW | 0 |
| ScrollBar | 0x88 | 0x50 | IDC_ARROW | 0 |

- 選ぶだけの ComboBox (CBS_DROPDOWNLIST) を引き継いだ隠れたウィンドウ: WM_NCCREATE が様式から WS_VSCROLL を外す。WM_CREATE は開く一覧を作って自分へ WM_PARENTNOTIFY (番号 1000) を送り、高さを tmHeight + 8 にし、最後のエラーは 0。WM_SETFONT は同じ決まりで高さを変えて 1。CB_ADDSTRING は足した位置、CB_SETCURSEL は選んだ位置 (範囲の外は -1 で選びはそのまま)、CB_RESETCONTENT は 1。文字の欄が無いので WM_SETTEXT と CB_LIMITTEXT は ERROR_INVALID_COMBOBOX_MESSAGE で -1。
- 見えない親の中の子の SetWindowPos: WM_WINDOWPOSCHANGING の後、長方形が変わらなければ終わり。変われば WM_NCCALCSIZE (1) と WM_WINDOWPOSCHANGED。座標は親のクライアントの左上から。
- CI の実機 (英語、Windows Server 2025) は既定のフォント (SYSTEM_FONT) の高さが 18 でなく 16 (stock.diff) なので、WM_SETFONT の前のコンボボックスの高さは 26 でなく 24。WM_SETFONT の後は同じ (guest/windows-2025/qlieconf.diff)。

## SysListView32 の状態と知らせ (guest/listview.golden、CI の Windows、2026-12-26)

- 測ったのは隠れた親の中のレポート表示の一覧。作ると親に WM_NOTIFYFORMAT と WM_QUERYUISTATE を送り、様式は変えない。
- 状態の変更は LVN_ITEMCHANGING (変える欄だけの新旧)、変更、値が違うときの LVN_ITEMCHANGED の順。フォーカスを移すときは、移す先の CHANGING の後に今の項目を外す。親がそれを拒むと、フォーカスは残り、移す先の他の欄だけが変わる。
- LVS_SINGLESEL の一覧で選ぶと、先に他の選んだ項目かフォーカスのある項目の選びを外す。選んだ状態で足すと、その前にも選んだ項目を外すので、同じ項目に CHANGING が二度来ることがある。
- 番号 -1 の選びとフォーカスの解除は全ての項目に CHANGING を送る。選びの解除は選んだ項目だけ。LVS_SINGLESEL の全ての選びは何もせず FALSE。
- LVM_DELETEITEM は選びを外し、フォーカスは次の (終わりなら前の) 項目へ移してから LVN_DELETEITEM。他の項目が無ければ移さない。LVM_DELETEALLITEMS と破棄は LVN_DELETEALLITEMS の後、親が 0 なら終わりの項目から LVN_DELETEITEM。
- 文字を渡していない副項目 (列の無い番号も) と LPSTR_TEXTCALLBACK は、読むたびに LVN_GETDISPINFOA で問う。
- LVM_GETCOLUMNWIDTH の範囲の外の番号は終わりの列の幅。LVM_INSERTCOLUMNA の範囲の外は終わりに足す。

## SysListView32 のキー (guest/listkeys.golden、CI の Windows、2026-12-27)

- WM_GETDLGCODE は DLGC_WANTARROWS | DLGC_WANTCHARS。WM_KEYDOWN は先に LVN_KEYDOWN を送り、親が 0 でない値を返すと何もしない。WM_KEYUP は何もしない。
- 修飾キーの無い移動は、フォーカスのある項目の選びを外し (選んでいなくても CHANGING は送る)、選んだ項目の選びを順に外し、フォーカスを外してから移る先を選ぶ。端の先へ出る上下は何もしない。Home・End・左右は同じ項目でも選び直す。
- LVS_SINGLESEL の移動は修飾キーに依らず、フォーカスを外し、選びを外し、移る先を選ぶ。
- Ctrl の移動はフォーカスだけを移す。Shift の移動は起点 (LVM_GETSELECTIONMARK) からの範囲を選び、外を外す。起点が無ければ修飾キーの無い移動の後にフォーカスを立て直す。
- 親がフォーカスを手放すのを拒むと、移る先には何もしない。選びを外すのを拒んでも続ける。
- Ctrl と空白は選びを入れ替えて起点にする。Shift と空白は起点からフォーカスまでを選ぶ (起点が無ければ、フォーカスのある項目へ修飾キー無しで移るのと同じ)。空白だけの WM_KEYDOWN は何もせず、WM_CHAR の空白が (Ctrl が無ければ) フォーカスのある項目を選ぶ。
- 項目があれば Enter は NM_RETURN と LVN_ITEMACTIVATE。NMITEMACTIVATE の iItem はフォーカスのある項目 (無ければ -1)、ptAction は (-1, -1)、uKeyFlags は Ctrl が 2・Shift が 4。uNewState・uOldState・lParam は定まらない値。
- 起点は、フォーカスを立てると (無ければ) その項目になり、前に項目を足すと後ろへ、前の項目を消すと前へ動き、終わりを越えれば終わりの項目になる。

## SysListView32 のページ送りと先頭の行 (guest/listpage.golden、CI の Windows、2026-12-27)

- 隠れた一覧の行の高さは 16 画素 (既定のフォント) で、行は y=0 から並ぶ。LVM_GETCOUNTPERPAGE はクライアントの高さを 16 で割った数で、0 もある。LVM_GETITEMRECT の LVIR_BOUNDS は、左 0、右は列の幅の合計、上は (項目 - 先頭の行) × 16。
- PageDown は、フォーカスが一番下の完全に見える行より上ならその行へ、そうでなければ (ページ - 1、少なくとも 1) だけ下へ移る。PageUp は、フォーカスが先頭の行より下なら先頭の行へ、そうでなければ同じ数だけ上へ移る。端で止まる。フォーカスの無い一覧は先頭の一つ前にあるとみなす。
- 移るキーは、知らせを全て送った後に、移る先が見えるまでだけ先頭の行を動かす。0 行のページでは移る先の次の行が先頭になる。親がフォーカスを手放すのを拒んで移らなければ動かさない。空白と WM_CHAR は動かさない。
- LVM_ENSUREVISIBLE は無い項目に FALSE。一部だけ見える行を許す指定は効かない。
- 大きさを変えても、項目を足しても消しても先頭の行は変わらず、全て消すと 0 に戻る。
- Ctrl を押した空白の WM_KEYDOWN は、その後の WM_CHAR を一つ受け流させる (何もせず TRUE)。回数は重なり、文字は何でもよい。親が LVN_KEYDOWN に何を返しても、フォーカスが無くても同じ。

## SysListView32 のフォントと当たり判定 (guest/listfont.golden、CI の Windows、2026-12-27)

- WM_SETFONT を受けていない一覧の WM_GETFONT は Segoe UI 高さ -12 のフォント。行の高さはどのフォントでも tmHeight + 1 で、1 ページの行数はクライアントの高さをそれで割った数。
- LVM_GETSTRINGWIDTH は GetTextExtentPoint32 の幅そのもの。
- 標準のフォント DEFAULT_GUI_FONT を WM_SETFONT した一覧は、CreateFontA(-11, "MS Shell Dlg") のフォントと行・矩形・当たりが同じ (節 gui)。
- LVM_GETITEMRECT の LVIR_ICON は左右とも 2。LVIR_LABEL は 2 から初めの列の幅まで。LVIR_SELECTBOUNDS は 2 から、2 + 字の幅 + 8 と初めの列の幅の小さい方まで (空の字は 47 + 2 と列の幅の小さい方)。
- LVM_HITTEST は、x が 2 以上で SELECTBOUNDS の右端より左の行で、項目の番号と LVHT_ONITEMLABEL (4)。ほかは -1、LVHT_NOWHERE (1)、項目 -1。subitem は書かない。

## システムの範囲のメッセージの PostMessageA (guest/postsys.golden、CI の Windows Server 2025、2026-12-22、体験版 4666 の 2 回目の起動)

- 番号 0x20000 以上は、宛先を確かめる前に ERROR_INVALID_PARAMETER で FALSE。0x400 から 0x1FFFF はそのまま積み、最後のエラーを変えない。
- WM_USER より下は、無効なウィンドウなら番号によらず ERROR_INVALID_WINDOW_HANDLE。有効なら番号で決まる: 多く (WM_COMMAND など) はそのまま積み、ポインタを渡すもの (WM_SETTEXT など) は ERROR_MESSAGE_SYNC_ONLY (1159)。WM_CREATE・WM_COPYDATA などは先に lParam の先を読み、読めなければ ERROR_NOACCESS、NULL なら 1159。0x38 と 0x53 は中身が 0 の構造体に ERROR_INVALID_PARAMETER。
- WM_CHAR・WM_DEADCHAR・WM_SYSCHAR・WM_SYSDEADCHAR・WM_IME_CHAR の wParam は下位の 1 バイト、WM_CHARTOITEM・WM_SETHOTKEY・EM_SETPASSWORDCHAR・WM_IME_COMPOSITION・WM_MENUCHAR・0x159 は下位の語だけになる (ANSI コードページ 1252)。
- CB_DIR と LB_DIR は wParam に 0x2000 (DDL_POSTMSGS) が付く。0x60 はウィンドウへなら 0x80000000 が付き、スレッドへならそのまま。
- hwnd が NULL の CB_GETLBTEXT と LB_GETTEXT は、最後のエラーが ERROR_INVALID_WINDOW_HANDLE で TRUE を返し、何も積まない。
- 0x3C は ERROR_ACCESS_DENIED、0x11B は ERROR_INVALID_MESSAGE、WM_GESTURE (0x119) は NULL の lParam に ERROR_INVALID_PARAMETER。
- ポインター・タッチ (0x230-0x257)、DWM と拡大率 (0x2E0-0x349)、DDE (0x3E0-0x3FF) は、でたらめな lParam での全番号の試しが実機のプロセスを STATUS_HEAP_CORRUPTION で落としたので測っていない。

## スクリーンセーバーの設定 (guest/spisaver.golden、808、2026-12-21、体験版 b502)

- SystemParametersInfoA(SPI_GETSCREENSAVEACTIVE) は fWinIni 0 から 3 のどれでも TRUE で 0 を書く。最後のエラーは、プロセスで最初の呼び出しだけ 0、後は前のまま。受け手が NULL なら FALSE と ERROR_NOACCESS。
- SPI_SETSCREENSAVEACTIVE (uiParam 0・1、fWinIni 0・SPIF_SENDCHANGE) は TRUE で最後のエラーを変えず、読む値は 0 のまま (1 を渡しても変わらない)。このスレッドの隠れたトップレベルのウィンドウには何も届かない。

## スクロールバーの範囲と隠れたウィンドウの SetWindowPos (guest/scrollbars・wizform.golden、808、2026-12-22、体験版 c02c)

- ページが最大と最小の差以下のバーが様式 (WS_HSCROLL・WS_VSCROLL) に現れ、クライアントを 17 縮める。様式が変われば枠を変える列 (0x46・0x83・0x47・0x05) を送る。
- どちらのバーも動かせなければ 0x5A7 (ERROR_NO_SCROLLBARS)。覚えの無い GetScrollInfo は何も書かずに FALSE と 0x5A7。
- バーの見えないまま枠を変えなかった SetScrollInfo の次の SetScrollInfo と、最後のバーを消した SetScrollInfo は最後のエラーを 0 にする。他は変えない。
- 隠れた題名の欄のあるウィンドウの SetWindowPos (0x14) は、大きさだけが変われば WM_WINDOWPOSCHANGED の旗に SWP_NOMOVE と SWP_NOCLIENTMOVE が付く。

## ダイアログと最後のエラー・像の Static (guest/oncedialog.golden・guest/dialog.golden の image、CI の Windows、2026-12-20)

- プロセスで最初のダイアログを作ると、GetSystemMetrics の初めての準備 (最後のエラーを 0 にする) と SM_CXSIZE の準備の両方が済む。後の GetSystemMetrics(0) と SM_CXSIZE は最後のエラーを変えない。
- DialogBoxParamA は毎回 WM_SETFONT の前に最後のエラーを 0 にする。子を作るときは msctls_progress32 (comctl32) だけが ERROR_INVALID_HANDLE (6) を残すので、WM_INITDIALOG は 6 で入る。他の子は変えない。
- 壊すときは 0x90 の前に最後のエラーを 0 にし、DialogBoxParamA から戻ったときの最後のエラーは 0。
- SS_BITMAP の Static への STM_SETIMAGE (IMAGE_BITMAP) は前の像 (初めは 0) を返し、最後のエラーを変えない。左上を動かさずにウィンドウとクライアントをビットマップの大きさにする (SS_REALSIZEIMAGE でも同じ)。様式は変えない。STM_GETIMAGE は今の像、二度目の STM_SETIMAGE は一度目の像を返す。

## ダイアログの一度だけの準備 (guest/childdlg・childdlgerr.golden、808、2026-12-21)

- WM_CHANGEUISTATE の前に最後のエラーを 0 にするのは、プロセスで初めてのダイアログだけ。先に comctl32 の棒 (msctls_progress32) を作って
  いれば、初めてのダイアログでもしない。
- SM_CXSIZE の準備を済ませるのは、棒か、WS_VSCROLL のある Edit・ComboBox を作るときだけ (どのダイアログでもではない)。

## ダイアログの枠 (WS_EX_DLGMODALFRAME) の隠れたウィンドウ (guest/wizpop.golden・wizscroll.golden、808、2026-12-22、体験版 c02c)

- 枠の幅は題名の欄のあるウィンドウと同じ。拡張の様式には WS_EX_WINDOWEDGE が足される (0x001 も 0x101 も 0x101)。題名の欄だけ・題名の欄とシステムメニューだけのポップアップも同じ枠で、WM_GETMINMAXINFO は来ない (重なるウィンドウには来る)。
- 題名の欄のアイコン (WM_GETICON の 2・0・1) を、普通の枠はウィンドウごとに一度だけ尋ねるが、ダイアログの枠は枠を描き直すたびに尋ねる。0 でない答えを受けた後 (アイコンを置いたウィンドウ) は、普通の枠と同じく尋ねない。
- SetScrollInfo (SIF_ALL) の描き直しの数: 様式が変われば枠の変化の後に 1 度 (最後のエラーを書く前)、その後に、範囲を動かせれば 3 度、動かせなければ 1 度。前の跡が最後のエラーを 0 にする側で、覚えが残るなら後の数は倍 (6 度・2 度)。
- GetScrollPos: 範囲を置いた後は位置で、最後のエラーは変えない。範囲が無ければ 0 と 0x5A7。枠を変えて最後のバーを消した直後は、GetScrollInfo は既定の範囲 (0..100) を答えるのに GetScrollPos は 0 と 0x5A7。壊したウィンドウと NULL は 0x578、番号 7 のバーは 0x57。
- 位置だけの SetWindowPos (0x14): WM_NCCALCSIZE は来ず、WM_WINDOWPOSCHANGED の旗は 0x081D、その既定の処理が WM_MOVE だけを送り、アイコンを尋ねる。大きさだけは 0x101E と WM_SIZE。同じ長方形は WM_WINDOWPOSCHANGING だけ。
- 隠れたウィンドウの InvalidateRect は TRUE で、最後のエラーもメッセージも更新の領域も変えない。

## デスクトップのウィンドウの DC (guest/deskdc.golden、808、2026-12-20)

- GetDC(GetDesktopWindow()) は画面の DC (GetDeviceCaps の PLANES 1、TECHNOLOGY DT_RASDISPLAY) を返す。ReleaseDC(デスクトップ, DC) は 1、同じ DC をもう一度返すと 0。ReleaseDC(NULL, デスクトップの DC) も 1。どれも最後のエラーを変えない。BITSPIXEL は画面の色の深さ (808 は 32)。

## デスクトップ・画面の装置 (guest/deskname.golden、808)

- GetThreadDesktop と GetProcessWindowStation は何度呼んでも同じハンドルで、最後のエラーを変えない。スレッドの番号 0 は NULL。
- 名前は Default と WinSta0、種類は Desktop と WindowStation。入らなければ ERROR_INSUFFICIENT_BUFFER (122) で、要る大きさは A 版でも UTF-16 の大きさ。
  足りるときの大きさは A 版なら ANSI の大きさ。
- EnumDisplayDevicesA のモニターの StateFlags は 808 が 2、CI の仮想機 (windows-2025) が 3。golden の monitor の二行は CI の値で、808 では違う。
- shcore の GetDpiForMonitor (MDT_EFFECTIVE_DPI): DPI を知らないプロセスは 96・96。画面でない値は 0x80070006 で何も書かない。

## プロセスで最初の GetSystemMetrics の番号ごとの準備 (guest/oncemetricall.golden、808、2026-12-22、体験版 35b2)

- 番号 -1 から 0x61 と 0x1000・0x2000 から 0x2006 を、それぞれ新しいプロセスの最初の呼び出しにした。ほとんどの番号は一般の準備を済ませて最後のエラーを 0 にし、
  SM_CXSIZE の準備は残す。
- 0x1E と 0x34 は両方の準備を済ませる。0x5A と 0x2000 は何も済ませず、最後のエラーも変えない。
- -1・0x57・0x61 は自分のエラーのまま一般の準備を済ませる。

## メッセージの W 版の関数 (guest/msgwide・charmsg.golden、808、2026-12-21、体験版 47d8)

- GetMessage・PeekMessage で WM_CHAR を取り除くと最後のエラーが 0 になる (A 版も W 版も)。PM_NOREMOVE と他のメッセージでは変わらない。

## メニューの全ての欄と、行の作り直し (guest/formmenu.golden・formbar.golden・vclform.golden、808 で測った手順から位置を動かす呼び出しを除いたもの、2026-12-21、体験版 9ecf)

- InsertMenuItemA の fMask 0x3F は fState の印を付ける。MFT_RADIOCHECK の項目の GetMenuState には 0x200 が足され、サブメニューのある項目には足されない。区切りは渡した番号を残し、名前を捨て、状態は 0x803。
- 番号のあるサブメニューの項目も GetMenuItemID は -1。番号で探すと、中の項目が先で、後の普通の項目、最後の番号のサブメニューの項目の順に見つかる。
- RemoveMenu (MF_BYPOSITION) はサブメニューを壊さない。範囲の外と -1 は FALSE で最後のエラーを変えない。NULL は ERROR_INVALID_MENU_HANDLE。
- 項目の無いメニューは行を作らない。SetMenu で付けるとクライアントは題名の欄のすぐ下から始まり、WM_UAHINITMENU も来ない。
- ウィンドウのメニューを DestroyMenu で壊すと、GetMenu は壊れたハンドルを返し、行はそのまま残る。DrawMenuBar の WM_UAHINITMENU の答えは 0 になり、最後のエラーが 0 になる。別のメニューに替えると行が消える。
- WM_NCCREATE の中で SetMenu を呼ぶと、題名の欄の枠の用意が初めに最後のエラーを 0 にする。題名の欄にアイコンの無い WS_EX_TOOLWINDOW のウィンドウには WM_GETICON が来ない。

## 非表示メニューに既定の印が複数残るとき (guest/menurandom.golden、CI の Windows Server 2025)

- 通常項目を番号 10・11・12 の順に置く。11 を SetMenuDefaultItem で既定にし、10 に SetMenuItemInfoA の MIIM_STATE で MFS_DEFAULT | MFS_DISABLED を書くと、FALSE と ERROR_INVALID_PARAMETER (87) が返る。それでも 10 の状態は 0x1003、11 は 0x1000 になる (shrunk 0)。
- 両方を MIIM_STATE で書いても順序によらず、最初は成功し、次は同じエラーで両方の印が残る (shrunk 3・4)。GetMenuDefaultItem は通常は無効な 10 を飛ばして 11、GMDI_USEDISABLED では 10 を返す。
- 既定の項目に MFS_DEFAULT を重ねて書いても FALSE と 87。10 と 11 に印があるとき、10 に状態 0 を書くと成功して 10 の印が残る。その後 10 に 0x1003 を書いてから SetMenuDefaultItem で 11 を選び直すと 10 の既定の印は消え、無効の印は残る (4 列目)。
- 区切りやサブメニューに複数の印がある場合は未測定。

## メニューの既定の項目とメニュー全体の欄 (guest/menudefault.golden、CI の Windows、2026-12-22)

- SetMenuDefaultItem で選ぶ既定の項目は一つのメニューに一つ。この関数は区切りと無い項目を拒み (最後のエラーは変えない)、-1 は外す。灰色の項目も既定にできる。
- GetMenuDefaultItem は灰色の既定を GMDI_USEDISABLED が無ければ答えない (-1)。GMDI_GOINTOPOPUPS はサブメニューの既定へ下り、その中に答えるものが無ければ手前の項目を答える (deep.none・deeper・deepest)。
- GetMenuInfo・SetMenuInfo は cbSize が 28 で旗が 0x8000001F の中のときだけ通る。SetMenuInfo の様式は上の 6 ビットだけ。確かめる順は、NULL の構造体、頭、メニューのハンドル。

## メニューの行のある隠れたポップアップを動かす SetWindowPos(HWND_NOTOPMOST, 旗 0) と、活性の隠れたウィンドウの SW_SHOW (guest/swpmenu.golden、CI、2026-12-21、体験版 4025)

- 初めに最後のエラーが 0 になり、WM_WINDOWPOSCHANGING (旗 0、後ろの窓は他のアプリ)、大きさが変われば WM_NCCALCSIZE (1)、活性でなければ Z 順の WM_WINDOWPOSCHANGING (3) と活性化、長方形が変われば WM_WINDOWPOSCHANGED と WM_UAHINITMENU の順。TRUE、最後のエラーは 0。
- WM_WINDOWPOSCHANGED の旗: 活性にしながら両方変わると 0x8、活性のまま両方変わると 0xC、位置だけは 0x80D (WM_NCCALCSIZE は無く、既定の処理は WM_MOVE だけを送る)、大きさだけは 0x100E (WM_SIZE だけ)。WM_NCCALCSIZE の WINDOWPOS の旗はこれに 0x1800 を足したもの。活性で長方形が同じなら WM_WINDOWPOSCHANGING だけ。
- 活性化の間の WM_NCACTIVATE は、隠れたウィンドウでもメニューの行を描き、初めの WM_UAHINITMENU の後で題名の欄のアイコンを尋ねる。
- その後の ShowWindow(SW_SHOW) は活性化を送らず、WM_SHOWWINDOW、WM_WINDOWPOSCHANGING (0x43)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (0x10001847。前面を取れた 808 では 0x50001847)、WM_UAHINITMENU の順で 0。

## メニューの行の文字の組の字詰め (guest/menupairs.golden・menupairs.ja-golden・menukanji.txt、CI と 808、2026-12-21、体験版 4025・2199)

- 名前の幅は描く文字の幅の和に、続けて描く文字の組ごとの字詰めを足した幅。組の字詰めは名前の長さと前後によらない (41 文字の並びでも組の和と一致する)。
- 1252 (CI) は `Te`・`AV`・`LT` などが 1 狭く、`AJ`・`KJ`・`LJ`・`XJ` は 1 広い。932 (808) は `T.`・`Te`・`P.` (3 狭い) などと、かなの組 (`ブム`・`ごあ` など) が狭く、広くなる組は無い。漢字を含む組 (漢字と 765 文字、符号の順に隣り合う漢字) には無い。
- 間の下線の印は組を分けない (`T&ext` は `Text` と同じ)。`&&` の描く `&` は組を分け、タブも分ける。
- 932 の ff・fi・fl は一つの字形になる: `ff` は 1、`fff` は 1、`ffff` は 2、`ffi` は 1、`fffi` は 2 狭く、`ff.` は `f.` の字詰めを受けずに 1 だけ狭い。

## メニューの項目の全ての形 (guest/menufields・menuchange・menuquery・menuwide・menuodd・menuflag・menuload・menuradio.golden、CI の Windows Server 2025、2026-12-22)

- 項目は種類 (fType)・状態 (fState)・番号・サブメニュー・印の絵 2 枚・データ・名前・ビットマップの組。名前もビットマップも無く、持ち主が描くのでもない項目は
  区切りになり、区切りはいつも灰色で選べない。
- MENUITEMINFO の検査 (cbSize は 44 か 48、知らない旗・種類・状態、MIIM_TYPE と新しい三つの欄の組) は、メニューのハンドルの検査より先に
  ERROR_INVALID_PARAMETER。
- 種類の組では、ビットマップがあれば値はビットマップ、持ち主が描くならデータは名前の欄の値。
- ModifyMenu の MF_POPUP にメニューでない値を渡すと、サブメニューが外れて番号だけが付き、TRUE なのに最後のエラーは 0x579。
- 旗の上位 16 ビット: GetMenuState は -1 と 87、CheckMenuItem・EnableMenuItem は状態が変わるときだけ -1 と 1004 (ERROR_INVALID_FLAGS)、
  RemoveMenu・DeleteMenu はメニューを見る前に FALSE と 1004。CheckMenuRadioItem・SetMenuItemBitmaps・GetMenuString は 0x400 の他を見ない。
- RemoveMenu は番号でも入れ子の項目を外し、サブメニューを残す。
- CheckMenuRadioItem の番号の範囲は、在る番号のうち最も小さい項目 (区切りを除く) のあるメニューの中だけに働く。
- GetMenuItemInfo の MIIM_TYPE は、名前を写さなかったとき dwTypeData を 0 にする。メニューでないハンドルは GetMenuString と同じく 87。
- GetMenuStringW の大きさ -1 は名前を写さず、初めの単位と名前の長さの所の単位だけを 0 にする。GetMenuStringA の -1 は全てを写す。
- 雛形: 版は 0 と 1 だけ。種類の 0x4 は 0x4000 (右寄せ) になる。持ち主が描く項目のデータは名前の番地で、古い形では名前が付かない。
  拡張の形の境は雛形の初めから数え、雛形の番地が 4 の倍数でなくても読める。
- 日本語版 (808、932) でも同じ形で、名前だけがコードページで変わる: CP932 に無い é は e、€ は ?、サロゲートは単位ごとに ?。入れ物に入り切らない 2 バイトの文字は丸ごと書かない (guest/menuquery.ja-golden・menuwide.ja-golden)。
- 拡張の形の、持ち主が描く項目の名前は、Windows Server 2025 では GetMenuItemInfo で読め、808 (10.0.26300) では空になる。sake は golden の Windows Server 2025 に合わせる。
- GetMenuCheckMarkDimensions は 96 dpi で 0x000F000F。
- どの関数も、プロセスで最初の GetSystemMetrics の準備をしない (guest/oncemenuitems・oncemark.golden)。

## メニューを作って変える (guest/menuedit.golden、808、2026-12-21、体験版 2199)

- CreateMenu・CreatePopupMenu は項目の無いメニューを作り、最後のエラーを変えない。
- InsertMenuA の MF_BYPOSITION は、数を越えた位置と 0xffffffff なら末尾に足す。MF_BYCOMMAND は入れ子の下のメニューまで探してその前に入れ、見つからなければ呼んだメニューの末尾に足す。
- MF_POPUP の項目の GetMenuItemID は 0xffffffff。GetMenuState の上のバイトは下のメニューの項目の数。区切りは state 0x803 (MF_SEPARATOR と MFS_GRAYED)・番号 0・文なし。
- ModifyMenuA は同じ探し方で、項目を渡した旗・番号・文で置き換え、前の印は残らない。サブメニューの項目を文の項目に替えるとサブメニューは残り、別のサブメニューに替えると前のものを壊す。見つからなければ ERROR_MENU_ITEM_NOT_FOUND (0x5b0)、壊したメニューのハンドルは 0x579。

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
- EndDialog で終わったダイアログを壊すときは、活性でも非活性化もフォーカスを外す知らせも送らない (0x0090・WM_DESTROY・WM_NCDESTROY
  だけ)。前面 (dxclick) でも前面でなくても (dxmenu) 同じで、SetWindowPos で隠した活性のウィンドウ (swphide) とは違う
- ボタンの上の左の押しは、ボタンが捕まえて押した見かけになる。中で離すと捕まえを放してから WM_COMMAND (BN_CLICKED) を親へ送る
- クライアントの大きさを変える旗 0 の SetWindowPos は、隠れた重なるウィンドウへ WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・前面にしない
  活性化・WM_WINDOWPOSCHANGED (旗 0x100A: 位置は同じ) の中の WM_SIZE の順に送る。大きさが同じなら WM_NCCALCSIZE と
  WM_WINDOWPOSCHANGED は無い
- 矢印のカーソルのクラスの窓の WM_SETCURSOR の既定の処理は、クライアント領域でも枠・題名の欄でも矢印を据えて FALSE を返す

## 一度だけの準備の前置きと枠を変えない拡張の様式 (808、2026-12-20)

- SetCursor・CharUpperA・SwapMouseButton は、プロセスで最初の GetSystemMetrics の準備を済ませない (guest/oncesetcursor・oncecharupper・swapbutton.golden: 後の最初の AdjustWindowRect(Ex) が最後のエラーを 0 にする)。三つとも最後のエラーを変えない。
- SwapMouseButton(FALSE) は入れ替えていない機械で 0 を返す (TRUE はシステムの設定を変えるので測っていない)。
- WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW は AdjustWindowRectEx の長方形を変えず、重なるウィンドウの長方形も拡張の様式 0 と同じ。GetWindowLongA(GWL_EXSTYLE) は渡した値に WS_EX_WINDOWEDGE を足したもの (guest/exbits.golden)。

## 一行の文字を測る DrawTextA (guest/drawtext.golden、808、2026-12-22、体験版 b502)

- DT_CALCRECT と DT_EXPANDTABS で、制御文字も `&` も無い一行: 左上は変えず、右は左に GetTextExtentPoint32A の幅、下は上に tmHeight を足した所 (32 ビットで回る)。tmHeight を返し、最後のエラーは毎回 0。長さ -1 は終わりの 0 まで。

## 他のプロセスの見えるウィンドウがあるときに作る見えるポップアップ (guest/fgchain.golden、CI の Windows、2026-12-21、3 回同じ、体験版 c02c)

- 前面でない活性の見えるポップアップを持つプロセス A が runas で B を起こし、B が CreateProcessA で起こした C が同じ見えるポップアップを作る。C の受ける列は、活性のウィンドウが無いときに作る列 (guest/createvis.golden) と同じ (WM_NCACTIVATE (0)、前面にはならずフォーカスだけを持つ)。
- C を壊すときは、非活性化のメッセージは WM_IME_SETCONTEXT (0) だけ。
- A のウィンドウは何も受けず、見えるまま、フォーカスも持ったまま。
- WM_IME_NOTIFY は利用者の IME の設定で来るかどうかが違うので、ゲストは書かない。

## 全てを待つ MsgWaitForMultipleObjects (guest/msgwaitall.golden、CI の Windows、2026-12-22、体験版 2037)

- 全ての対象がシグナルで新しい入力もあるときに解ける。どちらが先に揃っても、対象の後の投函・投函の後の対象・タイマの期限でも解ける (block.*)。対象が無ければ入力だけを待つ (now.none.*)。
- 期限が切れれば自動のイベントを取らない (two.one.kept)。解ければ取る (taken.left・two.both.left)。
- 新しい入力があって対象の揃わないまま期限が切れると、列の合図が立ったまま残る。PeekMessageA で列を空にしても消えず、後の fWaitAll の待ちを、入力の無いまま対象だけで一度解く (late.signal)。一つを待つ待ちも一度だけ WAIT_OBJECT_0 + nCount で解き (stale.any)、シグナルの対象が先に選ばれれば合図は残る (stale.object)。新しい入力でその場で答える待ちは合図を使わない (stale.post・stale.ready)。
- 0x4BF (QS_ALLINPUT から QS_SENDMESSAGE を除いたもの) は、別のスレッドの SendMessageA を数えない (sent.all・sent.any)。

## 列の状態の印: GetQueueStatus・GetInputState・MsgWaitForMultipleObjects (guest/queuestat・inputstate・inputscan・msgstate.golden、CI の Windows、2026-12-22)

- GetQueueStatus は上位の語に列にある種類、下位の語に最後に尋ねてから入った種類を、尋ねた種類だけ答え、尋ねた種類の新しい印を降ろす (posted・posted.more)。知らない種類の旗は ERROR_INVALID_FLAGS で 0、何も降ろさない (bad・bad.high)。GetInputState は QS_KEY と QS_MOUSEBUTTON だけを見て降ろす。
- 取り出しは、選んだ番号の範囲が及ぶ種類の印だけを降ろす。QS_POSTMESSAGE はいつも降りる。QS_ALLPOSTMESSAGE は範囲が無いか 0 から 0xFFFFFFFF のときだけ (posted)。
- キー (0x100 から 0x109) とボタン (0xA1 から 0xA9、0x201 から 0x20E) は範囲どうしの重なりで決まる。最初の番号が最後より大きい範囲は、最初が並びの頭より後で最後が並びの尾より前のときだけ及ぶ (edge)。マウスの動き (0xA0・0x200)、タイマ (0x113・0x118)、描き直し (0x0F) は番号の一つずつが範囲に入るかで決まり、逆さの範囲は何も含まない (scan・turned)。最後が 0 なら上限が無い。
- WM_QUEUESYNC (0x23) だけの範囲は、キー・マウスの動き・ボタンの印を全て降ろす。
- 装置から届いたマウスの動きの印は、及ぶ取り出しを二度しないと降りない (raw)。一度目は動きを列へ移すだけ。
- 期限の来たタイマは、読まずに尋ねても印が立ち直らない。覗くと、次の周期でまた立つ (unread・peek)。
- MsgWaitForMultipleObjects は待つ種類のどのビットも受け、知らないビットでも最後のエラーを変えない (mask)。QS_PAINT の印は、更新の領域が空から空でなくなったときに立つ (paint.new・paint.peeked・paint.valid)。
- ボタンの取り出しの間は他の口が最後のエラーを書くことがあるので、ゲストは取り出しの後の最後のエラーを出さない。見せたウィンドウへは他のプロセスが遅れてメッセージを投函するので、列が静まるまで待ってから測る。

## 別のスレッドのウィンドウの SetWindowPos・SetForegroundWindow・SetWindowTextA・GetDC (guest/otherwin.golden・othershow.golden、808、2026-12-21・22、体験版 a3fd)

- 隠れた重なるウィンドウへの SetWindowPos(HWND_NOTOPMOST, 0x43): 呼んだスレッドが WM_WINDOWPOSCHANGING (0x43)・WM_SYNCPAINT (wParam 4)・WM_WINDOWPOSCHANGED (0x10001843) を持ち主へ一つずつ送り、全ての答えの後に TRUE。後ろの窓はほかのアプリのウィンドウ。活性にも前面にもしない。見えて前面のウィンドウへは WM_WINDOWPOSCHANGING だけ。
- WM_SYNCPAINT の既定の処理は WM_NCPAINT (1) と WM_ERASEBKGND を送る。クラスのブラシ COLOR_WINDOW + 1 はクライアントを 0x00FFFFFF で塗る。
- SetForegroundWindow は待たずに TRUE。持ち主が後で WM_WINDOWPOSCHANGING (3)・WM_ACTIVATEAPP・WM_NCACTIVATE (1)・WM_ACTIVATE (1)・WM_SETFOCUS を受ける (InSendMessage は FALSE。もう先頭にあるので WM_WINDOWPOSCHANGED は無い)。
- SetWindowTextA は WM_SETTEXT の答えまで待つ (見えていれば中で WM_NCUAHDRAWCAPTION)。GetDC・ReleaseDC は持ち主に何も送らない。どれも最後のエラーを変えない。
- 前面にする列は、前面を取れた 5 回 (同じ出力) のもの。前面を取れない実行では SetForegroundWindow が FALSE を返し、持ち主は前面にならない活性化 (WM_NCACTIVATE (0)) を受ける。otherwin.c がマウスのメッセージを書かないようにしたのは測った後で、測った出力にマウスのメッセージは無い。

## 別のスレッドのウィンドウの題名 (guest/othertext.golden、808 実機、2026-12-22、体験版 a3fd)

- GetWindowTextA は別のスレッドのウィンドウへ WM_GETTEXT を送って答えを待つ。手続きに渡る入れ物は呼ぶ側の入れ物と別の番地で、中身は初期化されていない (最初の値は実行ごとに違った)。
- 手続きの答えが 0 でなければ、終わりの 0 までが呼ぶ側の入れ物に写る。その先に手続きが書いたバイトは写らない。答えが 0 なら、呼ぶ前に書いた先頭の 0 だけが残る。
- 返す長さは、手続きの答え (符号の無い数) と大きさ + 2 の小さい方。
- 入れ物の先頭から大きさの分に書けない番地があれば、手続きを呼ばずに 0 (最後のエラーは変えない)。負の大きさは手続きを呼ばずに 0 で、最後のエラーは 0。
- GetWindowTextLengthA は手続きの答えをそのまま返す。

## 別のスレッドの子の順を変える SetWindowPos (guest/childback.golden、808、2026-12-22、体験版 9ecf)

- 子を作ったスレッドの手続きが、そのスレッドの上でメッセージを受ける。呼んだ側はそれが終わるのを待ち、順は同じスレッドから呼んだときと同じになる。

## 別のプロセスのウィンドウへの SendMessageA・PostMessageA と InSendMessage (guest/childproc.golden、808、2026-12-21、3 回同じ)

- 子のプロセスが親のウィンドウへ SendMessageA(WM_APP+1) で送ってから PostMessageA(WM_APP) で投函すると、親の PeekMessageA の繰り返しでは送ったものが先に手続きへ渡り (InSendMessage は TRUE)、手続きの戻り値 (0x55) が子の SendMessageA の答え。投函したものはその後で DispatchMessageA から手続きへ渡り、InSendMessage は FALSE。

## 前面でない組の中で見せる・前へ出す・活性を移す・壊す (guest/wizshow.golden、CI の Windows と 808、2026-12-22、体験版 c02c)

Delphi の形: 見えるポップアップ app (0x94CA0000) が隠れた main を持ち、main がフォーム form (0x06CA0000) を持ち、form の中に page、page の中に inner。
前面は他のアプリで、app は前面でない活性。

- SW_SHOWNORMAL(form): WM_SHOWWINDOW、WM_WINDOWPOSCHANGING (0x43、後ろの窓は main)、app へ WM_NCACTIVATE (0)・WM_ACTIVATE (0)、form へ
  WM_WINDOWPOSCHANGING (3)・WM_NCACTIVATE (0)・WM_ACTIVATE (1)、form・page・inner の WM_NCPAINT と WM_ERASEBKGND、WM_WINDOWPOSCHANGED
  (0x10001847)、WM_SIZE、WM_MOVE。WM_ACTIVATEAPP は送らない。
- フォーカスの移り (一番上の親が違う): 失う側へ WM_KILLFOCUS (エラーは前のまま)、次に最後のエラーを 0 にして WM_IME_SETCONTEXT (0)、得る側へ
  WM_IME_SETCONTEXT (1)・WM_SETFOCUS。
- 見せた form は隠れた main の下に置かれたままで、初めの SetWindowPos(form, HWND_TOP, 3) は最後のエラーを 0 にし、form・main・app の順に
  WM_WINDOWPOSCHANGING (自身は 3、他は 0x13) を送り、form・page・inner を描き直し、WM_WINDOWPOSCHANGED (0x1803) を送る。二度目は並びが変わらない
  ので WM_WINDOWPOSCHANGING だけ。0x13 (SWP_NOACTIVATE) なら旗は全て 0x13。
- 活性でないものを SetWindowPos(HWND_TOP, 3) で前へ出すと、前へ出す WM_WINDOWPOSCHANGING の後に SetActiveWindow と同じ列を送る。組の一番上の form
  なら自身への WM_WINDOWPOSCHANGING だけで最後のエラーを変えず、下の app なら 0 にして組の全てへ送る。
- 活性の form の破棄は、app が見えていても活性を渡さない (直の持ち主 main は隠れている)。WM_IME_SETCONTEXT (0) だけを送り、活性もフォーカスも無くなる。
- 前面でない間は、ポインタの下にあってもマウスのメッセージは来ない。
- 808 は WM_SETFOCUS の後の最後のエラーが 2 (日本語の IME) の他は同じ。

## 前面にいないプロセスの重なりの順 (guest/raiseback.golden、CI の Windows、2026-12-22、体験版 9ecf)

- 前面にいるプロセスの SetWindowPos(HWND_TOP、0x33・0x233) と作成は、ウィンドウを本当の先頭へ動かす (0x33 は組ごと)。
- 前面にいないプロセスでは、見えるウィンドウを越えない。作ったウィンドウと、最も前の見えるウィンドウより後ろにいたウィンドウは、そのすぐ上に入る。もう上にいるものは動かない。
- 前面にいないプロセスの全てが隠れていれば、0x33 は並びを変えない。持ち主が自分のウィンドウの並びから離れているときだけ、持ち主がその終わりのすぐ下へ来る。

## 前面のスレッドを問う測定 (guest/threadinfo.golden、CI の Windows、2026-12-22、3 回同じ)

- 前のゲストが最後の入力を受けていると、見せたウィンドウは前面にならず GetGUIThreadInfo(0) は他のプロセスのスレッドを答える。入力を送ってから SetForegroundWindow を呼ぶと、呼んだスレッドになる。

## 動かした隠れたウィンドウの ShowWindow(SW_SHOW) (guest/showmoved.golden、808、2026-12-21、体験版 e155)

- WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN の重なるウィンドウを隠したまま作り、MoveWindow で動かすと、その場で WM_MOVE と WM_SIZE が届く。それでも初めて見せる ShowWindow(SW_SHOW) は、前面の活性化と WM_WINDOWPOSCHANGED の後に WM_SIZE と WM_MOVE をもう一度送る。
- 枠を変える SetWindowPos (0x37) と、同じ長方形への MoveWindow も、この「まだ送っていない」印を変えない。
- WM_IME_NOTIFY の数・WM_SETFOCUS のときの最後のエラー・WM_SYNCPAINT は実行ごとに変わるので、このゲストは書かない。
- CI の実機 (Windows Server 2025) は showpoparea と同じく前面を取れない: GetForegroundWindow が自分のウィンドウでなく、WM_NCACTIVATE は 0 で、壊すときの非活性化の 4 つのメッセージが来ない。他の行は 808 と同じ (guest/windows-2025/showmoved.diff)。

## 動かしながら見せる SetWindowPos (unitywin・unityswap)

- 隠れた枠つきのウィンドウの場所と大きさを変えながら見せると、WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED の一続きで動かして見せ、WM_MOVE と WM_SIZE は WM_WINDOWPOSCHANGED の中で来る。
- 見えるウィンドウを同じ場所と大きさで見せ直すと、WM_WINDOWPOSCHANGING だけが来る。最後のエラーは 0。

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

## 大きいアイコンの WM_SETICON (guest/iconvis.golden、808、2026-12-22、体験版 c02c)

- アイコンが替わると、前のアイコン (無ければ 0) を返し、最後のエラーは ERROR_INVALID_HANDLE。同じアイコンなら何もせず、最後のエラーも変えない。
- 題名の欄のある見えるウィンドウでは、最後のエラーを替えた後で WM_NCUAHDRAWCAPTION (wParam 0x200C、lParam 0) が一度届く。大きさが 0 かどうか、前面かどうかによらない (別のウィンドウを見せて活性でなくしたものも、808 で同じ)。隠れたウィンドウと題名の欄の無いウィンドウには届かない。
- 替えた後の WM_NCACTIVATE の既定の処理は、題名の欄のアイコンを尋ね直す。大きいアイコンがあるので ICON_SMALL2 の一度で終わる。

## 大きさだけを測る DrawTextW (guest/drawcalc・wiztext・linkdraw の .ja-golden、808、2026-12-22、体験版 c02c)

- 旗 0x540 (DT_CALCRECT | DT_NOCLIP | DT_EXPANDTABS) と、それに DT_NOPREFIX を足した 0xD40。
- CR・LF・CR LF・LF CR はどれも一つの行の終わり。終わりの空の行も数える。答えは行の数 × tmHeight。
- タブは tmAveCharWidth × 8 の倍数のうち、今より右の次の位置。
- `&` は幅の無い印、`&&` は一つの `&` (DT_NOPREFIX では普通の文字)。
- 長さ 0 は 1 を返し長方形を変えない。長さ -1 の空の文字列は 1 を返し、右と下を左と上にする。どちらも最後のエラーは変えない。
- 右と下だけが変わり、左と上は渡したまま。行の終わりの他の文字が一つでもあれば最後のエラーは 0。
- 制御文字にも幅がある (書体と大きさごとに違い、0x1C-0x1F は 0)。

## 大きさのある題名つきのポップアップの ShowWindow(SW_SHOW) (guest/showpoparea.golden、808、2026-12-21)

- 前に出る隠れたウィンドウを SW_SHOW で見せる順は、WM_SHOWWINDOW (1, 0)、WM_WINDOWPOSCHANGING (旗 0x43、続けて 0x3)、WM_ACTIVATEAPP、WM_NCACTIVATE (1)、WM_ACTIVATE (1)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (旗 0x10001843)。大きさと位置は作ったときに送ったので WM_SIZE と WM_MOVE は来ない。答えは 0、最後のエラーは 0。
- WM_NCACTIVATE の既定の処理は、ウィンドウで最初の一度だけ WM_GETICON を 2, 0, 1 の順に尋ねる。wParam が 1 でも 0 でも同じ。
- 見えて前にいるウィンドウへもう一度 SW_SHOW すると、何も送らず、答えは 0 でない値、最後のエラーは変わらない。
- CI の実機 (Windows Server 2025) は、前のゲストのウィンドウが前面を持ったまま終わるので、このゲストのプロセスは前面を取れない: WM_NCACTIVATE は 0 で、壊すときの WM_NCACTIVATE・WM_ACTIVATE・WM_ACTIVATEAPP・WM_KILLFOCUS が来ない (順を変えた二度の実行で同じ。guest/windows-2025/showpoparea.diff)。

## 大きさを変えられる枠つきのウィンドウの MoveWindow (guest/movequiet.golden、CI の windows-2025、2026-12-22、体験版 113f)

- 負の幅と高さは WM_WINDOWPOSCHANGING の前に 0 になる。描き直しを求めなければ WM_WINDOWPOSCHANGING の旗に SWP_NOREDRAW が付くだけで、隠れたウィンドウの後の列は同じ。
- 今の長方形と同じかは、WM_GETMINMAXINFO の答えに収めた長方形で決まる。手続きが SM_CXMINTRACK (136)・SM_CYMINTRACK (39) より小さい ptMinTrackSize を書いても、その大きさより小さくはならない。
- WM_SIZE の中で同じウィンドウを動かすと、内側の MoveWindow が全部の列を送り、外側はそのまま終わる。
- 見えて活性のウィンドウを同じ長方形へ動かすと WM_WINDOWPOSCHANGING (と WM_GETMINMAXINFO) だけ。

## 太い枠の重なるウィンドウのシステムメニューと枠を変える SetWindowPos (guest/sysmenuthick.golden、808、2026-12-20)

- WS_OVERLAPPEDWINDOW (WS_CLIPCHILDREN つき) の隠れた重なるウィンドウの GetSystemMenu(FALSE) は、題名の欄のあるポップアップと同じ 7 つの項目 (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE) で、何度呼んでも同じハンドル。最後のエラーは変えない。
- GetMenuState: 区切りは 0x803、Windows の絵のある SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE は 0x20000000、SC_MOVE・SC_SIZE は 0 (最大化していない隠れたウィンドウでも SC_RESTORE は灰色にならない)。項目の名前は Windows の言語で変わる (808 は日本語)。
- InsertMenuItemA(位置 0): MIIM_TYPE と MFT_SEPARATOR は番号 0 の区切り (0x803)、MIIM_ID | MIIM_TYPE | MIIM_DATA (データ 0) は名前の項目を先頭に足して TRUE。最後のエラーは変えず、メッセージは送らない。
- 枠を変える SetWindowPos (0, 0, 0, 0): HWND_NOTOPMOST と 0x233 (SWP_NOOWNERZORDER つき) は WM_WINDOWPOSCHANGING (渡した旗)・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED を送り、WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の旗は 0x1a3f (SWP_NOZORDER・SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE を足す)。最後のエラーは変えない。HWND_TOP と 0x33 は列の初めに最後のエラーを 0 にし、旗は 0x183b (SWP_NOZORDER は足さない)。どちらも WINDOWPOS の後ろの窓は渡した値 (-2・0) でも自分でもない別のウィンドウ。
- ウィンドウで最初の枠の変化が SetWindowPos なら、その最後に WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) を送る (DrawMenuBar・SetMenu と同じ)。プロセスで最初の枠の変化だけが最後のエラーを 0 にする (2 つめのウィンドウでは 1234 のまま)。
- ウィンドウを 1936x1119 で作ると、画面 (808 は 2560x1440、CI は 1024x768) によって WM_GETMINMAXINFO の追う大きさで縮むかが変わるので、golden は 640x480 のウィンドウで取る。

## 子のあるウィンドウの更新の領域 (guest/clipchild.golden、CI の windows-2025、2026-12-23、16 ビットの SkiFree)

- WS_CLIPCHILDREN の無いウィンドウへ InvalidateRect で足すと、重なる見える子の更新の領域にも、重なった所だけを足す。bErase が 0 でも、子の WM_PAINT の処理の中で WM_NCPAINT と WM_ERASEBKGND が子へ届く。子の子へも同じように届く。
- WS_CLIPCHILDREN のウィンドウへ足しても、減らしても、子の更新の領域は変わらない。子が WS_CLIPCHILDREN なら、子の子で止まる。
- 更新の領域を ValidateRect で空にすると、子の WM_ERASEBKGND は求めなくなるが、次の WM_PAINT の処理の WM_NCPAINT は残る。
- WS_CLIPCHILDREN のウィンドウの更新の領域が子の下に全て隠れていると、消去を求めてあっても BeginPaint は WM_ERASEBKGND を送らず、rcPaint は 0,0,0,0、fErase は 0 で、求めは消える。

## 子のウィンドウへの SetMenu (guest/childmenu.golden、CI の Windows、2026-12-20)

- ダイアログの中の見える子と隠れた子 (Edit) への SetMenu は、何も送らずに FALSE。メニューでない値 (0x1234) なら ERROR_INVALID_MENU_HANDLE (0x579)、NULL と正しいメニューなら ERROR_CHILD_WINDOW_MENU (0x59c)。メニューの確かめが子の確かめより先。
- 子の GetMenu は子の番号 (ダイアログの項目の番号、見える子 0x67・隠れた子 0x6a) を返す。

## 幅で折り返す DrawTextW (guest/wraptext.ja-golden、808、2026-12-22、体験版 c02c)

- 旗 0x550 と 0xD50 (上の二つに DT_WORDBREAK)。22 の文を MS PGothic の 12 (普通) と 16 (太字) で、幅 0 から 500 まで測った。
- 長方形の幅が 0 以下か長さが 0 なら 1 を返し、長方形も最後のエラーも変えない。他は最後のエラーが 0、答えは行の数 × tmHeight、右と下は一番長い行の幅と高さ。
- 折り返せるのは塊の境だけ。空白とタブは一文字で一つ。全角の文字は一文字で一つで、行の頭に来られない文字が続けば一つだけ取り込む (二つ続けば二つ目は次の行の頭に来る)。ASCII と半角カナは空白か全角の文字まで続けて一つ (`-` や `(` の所では折らない)。
- 行の頭に来られない文字: 、。，．：；？！゛゜々‘’”）〕］｝〉》」』】°′″℃％￥￡～ と ASCII の , . ! ? ) ] } : ; %。
- 行の頭に来られる文字: ・ー ヽヾゝゞ、小さいかな、開く括弧、＄、全角の空白、ASCII の ( [ { $ \ ' "。 “ はこの文ではどちらとしても同じ結果になる (開く括弧と同じに扱う)。
- 使う幅は、長方形の幅と、空白を除いた一番広い塊の広い方。行の終わりの空白は入れば幅に数える。折り返した所の空白かタブは一つだけ消え、残りは次の行の頭に来る。
- GetTextExtentPoint32W はタブ・CR・LF を幅 0 で測る。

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

## 持ち主のある重なるウィンドウ・IsIconic (guest/ownedwin.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- 見える大きさ 0 のポップアップ (0x94CA0000) を持ち主に、隠れた重なるウィンドウ (0x06CF0000) を作る列と壊す列は、持ち主の無いときと同じ (最後のエラーも)。CREATESTRUCTA の hwndParent は持ち主。
- GetParent は NULL、GetWindow(GW_OWNER) と GetWindowLongA(GWL_HWNDPARENT) は持ち主。どれも最後のエラーを変えない。
- 持ち主を壊すと、持ち主の WM_UAHDESTROYWINDOW・隠す段の後で、持たれるウィンドウの WM_UAHDESTROYWINDOW・WM_DESTROY・WM_NCDESTROY、最後に持ち主の WM_DESTROY・WM_NCDESTROY。
- IsIconic は最小化していないウィンドウで 0 (最後のエラーは変えない)、NULL と無いハンドルは 0 と 1400。
- sha256 FFAA16CC…、4278 バイト、終了コード 42。

## 文字の挿入点 (guest/caret.golden、808、2026-12-21、体験版 9ecf)

- 挿入点はスレッドに一つで、位置は壊しても、別のウィンドウへ替えても、大きさが 0 か負でも残る。無いときの SetCaretPos と DestroyCaret は ERROR_ACCESS_DENIED。
- CreateCaret の NULL のウィンドウは ERROR_INVALID_WINDOW_HANDLE で、前の挿入点は残る。持つウィンドウを壊すと挿入点も無くなり、位置は残る。

## 文字の種類と、文字を進む・戻る関数 (guest/chartype・charpages・charedge.golden と ja-golden、CI の Windows と 808、2026-12-22)

- IsCharAlphaA・IsCharAlphaW は CT_CTYPE1 の C1_ALPHA から仮名 (CT_CTYPE3 の C3_KATAKANA・C3_HIRAGANA の 262 単位) を除いたもの。日本語版の A の関数が真になるのは ASCII だけ。
- CharNextW・CharPrevW が飛ばす印は、CT_CTYPE3 が C3_NONSPACING か C3_HIGHSURROGATE で C3_ALPHA でない単位。上位のサロゲートも印なので、CharNextW は上位のサロゲートを前の字と一緒に飛ばす。
- CharPrevW は今が初め以前なら今を返す。初めまで全て印なら一つ前。間が 1 バイトのときは初めより前を返す。
- CharNextExA・CharPrevExA が使えないコードページは、最後のエラーを ERROR_INVALID_PARAMETER にして 1 バイトずつ動く。CharPrevExA は今が初めから 1 バイトなら調べずに戻り、最後のエラーを変えない。コードページの表は 1252 と 932 で、既定の名前 (0 から 3) の他は同じ。
- 文字とキーの 24 個の関数はどれも、プロセスで最初の GetSystemMetrics の準備を済ませない (guest/oncekeys.golden)。

## 日本語版 Windows のメニューの行の文字の幅 (guest/menuchars.ja-golden・menu.ja-golden、808、2026-12-21、体験版 4025・2199)

- 808 のメニューの書体は Yu Gothic UI の 12 ピクセル (SPI_GETNONCLIENTMETRICS の lfMenuFont -12、太さ 400、96 dpi)。CI の Windows の書体と幅が違う文字がある (C・T・m・x・仮名など)。
- 項目の余白 14・項目の高さ 0x13・文字の高さ 0x0f は CI と同じ。既定の処理の前の UAHMEASUREMENUITEM の高さは 18 (CI は 16)。
- 漢字は 12、かなは文字ごとに違い、半角のカタカナは 1 バイトの文字の幅。932 の全ての文字 (外字の 0xF040 から 0xF9FC を除く) を測った。
- `&` は次の文字の下線の印で幅が無い (`&A` は 8、`A&B` は `AB` と同じ 15、終わりの `&` と `&` だけの名前は 0)。`&&` は `&` を一つ描く (幅 10)。`A&&&B` は A・&・B の 25、`A& B` は空白だけを足した 18。
- タブには幅が無い (`A` タブ `B` は 15)。

## 更新の領域の関数 (guest/validate・validatemore.golden、CI の Windows、2026-12-22)

- 隠れたウィンドウの更新の領域は変わらず、GetUpdateRgn は空 (hidden)。逆さの矩形は辺を入れ替えて扱い (upside)、面積の無い矩形は何も変えない (flat)。
- 領域でないハンドルは、InvalidateRgn では何も足さずに最後のエラーも変えず TRUE、ValidateRgn では ERROR_INVALID_HANDLE で TRUE、GetUpdateRgn では NULLREGION (region.bad_*)。
- GetUpdateRgn の bErase は、更新の領域が空でなく消去の印があるときだけ WM_ERASEBKGND を送る (erase)。更新の領域を全て減らすと消去の印も降りる (erased)。
- 親の更新の領域を変えると、覆われた見える子の更新の領域も変わる (tree・child.parent_cut)。子を変えても親は変わらない (child.add・child.cut)。

## 最上位のウィンドウの全ての重なりの順と EnumThreadWindows (guest/enumthread.golden、808、2026-12-22、体験版 9ecf)

- EnumThreadWindows は、そのスレッドの最上位のウィンドウ (隠れたもの、持ち主のあるものも) を重なりの順に渡し、既定の IME のウィンドウを終わりに渡す。始めの並びのうち途中で壊したものは飛ばす。0 を返せば止めて 0。
- ウィンドウの無い呼んだスレッドは TRUE。無い番号、終わったスレッド、ウィンドウもメッセージの列も持たない他のスレッドは ERROR_INVALID_PARAMETER を立てて TRUE。
- 見せるか活性にすると、自分を持ち主にするものをすぐ上に連れ、その下に同じ持ち主を辿る他のウィンドウと持ち主が続いて先頭へ行く。隠しても順は変わらない。SWP_NOZORDER・SW_SHOWNA のように順を変えない見せ方もある。
- 既定の IME のウィンドウのクラス名は、どのスレッドのものでも `IME`。

## 最小化と元に戻すこと (guest/minimize.golden、CI の windows-2025、2026-12-25、16 ビットの SkiFree)

- SW_MINIMIZE は、フォーカスを外し (WM_KILLFOCUS・WM_IME_SETCONTEXT)、WM_WINDOWPOSCHANGING (0x8170)・WM_NCCALCSIZE (0x9930)・WM_WINDOWPOSCHANGED (0x8130) を送ってから非活性にする。SW_SHOWMINNOACTIVE は非活性にせず、SW_SHOWMINIMIZED と CloseWindow は Z 順も変えない (0x8160・0x9924・0x8124)。後の三つは前面で活性のまま、フォーカスだけが無い。
- 最小化したウィンドウは (-32000, -32000) の 160x28 で、クライアントは左上の空の長方形。子はクライアントの左上と一緒に動く。WM_PAINT は届かない。
- WM_WINDOWPOSCHANGING の既定の処理は WM_GETMINMAXINFO を送るが、160x28 は追う大きさの範囲に収められない。
- 最小化したウィンドウを非活性にする WM_ACTIVATE の wParam は 0x00200000。
- SW_RESTORE・SW_SHOWNORMAL・OpenIcon は、WM_QUERYOPEN の後に前の長方形へ戻す。活性でなければ WM_NCCALCSIZE の後に前面で活性にし、活性だったなら WM_WINDOWPOSCHANGED の後にフォーカスを移す。どちらも最後に WM_ACTIVATE (1) を送る。ウィンドウと見える子は、その場で WM_NCPAINT と WM_ERASEBKGND を、後で WM_PAINT を受ける。
- 最小化してあるウィンドウへの SW_MINIMIZE と SW_SHOW は何も送らず 0x18。
- GetWindowPlacement の ptMinPosition は、最小化する前は (-1, -1)、一度最小化すれば元に戻しても (-32000, -32000)。
- 見せる前の最上位のウィンドウにも GetWindowPlacement は置き場を書く (guest/placehidden.golden)。
- 子のウィンドウの GetWindowPlacement は showCmd が 1 で、rcNormalPosition は親のクライアント領域の左上からの座標。渡した length は見ない (guest/placechild.golden)。
- 子を持つ、隠れたまま活性になったメニューのあるウィンドウへの SW_SHOWNORMAL は、活性化を送らず描いてから、WM_UAHINITMENU、WM_SIZE、WM_MOVE の順 (guest/showchildren.golden)。
- 見えない最上位のウィンドウへの SetWindowPlacement は、SW_HIDE なら MoveWindow と同じメッセージで移すだけ、SW_SHOWNORMAL なら移した後に ShowWindow と同じに見せる。長さが 44 でなければ ERROR_INVALID_PARAMETER で FALSE (guest/placeset.golden)。
- まだ WM_SIZE を送っていないメニューのある隠れたウィンドウへの SW_SHOWNORMAL は前面に出る (guest/showmenunormal.golden)。
- WM_SYSCOMMAND の SC_RESTORE (タスクバーのボタンが投函する) の既定の処理は、SW_RESTORE と同じ列で元に戻して 0 を返す。タスクバーの操作そのもの (投函の前の前面化) は実機未確認。
- 見える子を大きさを変えずに MoveWindow で動かすと (親は WS_CLIPCHILDREN)、WM_WINDOWPOSCHANGING (0x14)、親の WM_ERASEBKGND、WM_WINDOWPOSCHANGED (0x815) の順。前の長方形が親のクライアントの外だった子は、親の消去の後に WM_NCPAINT (1) と WM_ERASEBKGND も受け取る。親が最小化していれば位置の 2 つだけ。元に戻すとき、クライアントの外にある子は描かれない。

## 最後に取り出したメッセージの値と、送り手への先の答え (guest/msgstate・inputextra・queuestat.golden、CI の Windows、2026-12-22)

- GetMessageTime・GetMessagePos・GetMessageExtraInfo は、このスレッドが最後に取り出したメッセージの値。取り除かない PeekMessageA でも替わり、何も取り出せなければ前のまま (take.none)。一度も取り出していなければ 0 (early)。
- SetMessageExtraInfo は前の値を返し、次に取り出したメッセージが上書きする (extra)。投函したメッセージの追加の語は 0、SendInput の入力は渡した dwExtraInfo (inputextra)。
- ReplyMessage は送り手をすぐに起こし、手続きの戻り値は使われない。二度目と、送られた手続きの外では FALSE (sent・outside.reply)。InSendMessageEx は ISMEX_SEND (1)、答えた後は ISMEX_REPLIED (8) も立つ。
- PostThreadMessageA と PostThreadMessageW (threadw) は、列をまだ持たないスレッドと終わったスレッドに ERROR_INVALID_THREAD_ID (thread.without・thread.ended)。番地を持つメッセージは ERROR_MESSAGE_SYNC_ONLY。捨てる番号はスレッドを確かめる前に ERROR_INVALID_WINDOW_HANDLE で TRUE (thread.listbox)。

## 枠のあるウィンドウの SW_SHOWNORMAL (guest/shownormal.golden、体験版 2037)

- 隠れたメニューの行の無い枠のあるウィンドウへの SW_SHOWNORMAL は、SW_SHOW と同じ列を送って前面に出す。見えるウィンドウへの SW_SHOWNORMAL は WM_SHOWWINDOW を送らない。
- CI の実機 (Windows Server 2025) は前面を取れない: 見せる前に Shift を送って最後の入力を受けても同じで、WM_NCACTIVATE は 0、GetForegroundWindow は自分のウィンドウでなく、壊すときの非活性化の四つのメッセージが来ない。他の行は同じ (guest/windows-2025/shownormal.diff)。808 (Windows 11 26300) の前面を取れた回は golden と同じで、カーソルがウィンドウの中にあった分の WM_NCHITTEST・WM_SETCURSOR・WM_MOUSEMOVE だけが多く、前面を取れない回は CI と同じ列。

## 枠の太さと実行ファイルの版 (guest/framever・framever400・spi400・delphiapp400・movewin400・infostyle400・formmove400・formedge・formedge400.golden、CI と 808、2026-12-22、体験版 0e23・2037)

- 枠の太さは、プロセスの実行ファイルのサブシステムの版で決まる (ウィンドウのクラスの hInstance の版は使わない)。4.0・4.10・5.0・5.01・5.02・
  5.10 は互いに同じ、6.0・6.1・6.2 も互いに同じ。コンソールと GUI の違いは無い。3.10 はどちらとも違うので断る。
- 6.0 より古い版: 太い枠の無い題名つきの枠は 3 (上は 26)、SM_CXFRAME・SM_CYFRAME は 8、SM_CXPADDEDBORDER は 0、NONCLIENTMETRICS の
  iBorderWidth は 5 で iPaddedBorderWidth は 0、WM_GETMINMAXINFO の枠は 3。
- 6.0 から: 同じ枠は 8 (上は 31)、SM_CXFRAME・SM_CYFRAME・SM_CXPADDEDBORDER は 4。
- GetWindowInfo の cxWindowBorders・cyWindowBorders は枠の太さと同じ値で、6.0 より古い版の太い枠の無い題名つきのウィンドウは 3 (guest/infostyle400.golden)。
- WindowFromPoint が手続きに尋ねない範囲と WM_NCHITTEST の既定の答えの境は、縁の幅と題名の欄までの高さで決まり、決まり方は版によらない (guest/formedge・
  formedge400.golden)。外側の 2 画素の HTBORDER も同じ。

## 様式 0 の重なるウィンドウ・親の無い STATIC・CallWindowProcA・CharPrevA (guest/ovlzero・ovlstatic・oncecharprev.golden、808、2026-12-21)

- CreateWindowExA の様式 0 (WS_OVERLAPPED) の重なるウィンドウは WS_CAPTION | WS_CLIPSIBLINGS (0x04C00000)、拡張の様式 WS_EX_WINDOWEDGE になる。大きさ 0 は WM_GETMINMAXINFO の ptMinTrackSize (136x39) に広がり、WM_NCCALCSIZE の既定の処理のクライアントは高さ 0 (8, 31)-(128, 31)。WM_GETMINMAXINFO の最大の大きさは画面に依るので、golden は既定のホストの画面 (1024x768) の値に替えた。
- クラス STATIC の同じ様式の親の無いウィンドウ (体験版 c02c の Inno Setup の起動の部分 "InnoSetupLdrWindow") も同じ様式・長方形になり、題名を持ち、GetClassNameA は "Static"。プロセスで最初のウィンドウなら最後のエラーは 0。題名の欄のある親の無いウィンドウとして WM_DWMNCRENDERINGCHANGED (1) を取り出せる。
- SetWindowLongA(GWL_WNDPROC) は最後のエラーを変えない。CallWindowProcA は前の (Static の) 手続きを呼び、最後のエラーを変えない。Static の手続きは WM_DWMNCRENDERINGCHANGED・WM_UAHDESTROYWINDOW・WM_DESTROY・WM_NCDESTROY に 0 を返す。
- DestroyWindow は WM_DESTROY の手続きが最後のエラーを 1234 にしても、WM_NCDESTROY の前に 0 にする (壊すウィンドウ。子孫の WM_NCDESTROY は測っていない)。
- CharPrevA は最後のエラーを変えず、プロセスで最初の GetSystemMetrics の準備を済ませない (後の AdjustWindowRectEx が最後のエラーを 0 にする)。

## 様式から WS_VISIBLE を外して隠すウィンドウと、無いウィンドウへの ShowWindow (guest/restyle・showmissing.golden、CI の Windows、2026-12-22、体験版 9e38)

- 見える、題名の欄のある重なるウィンドウの GWL_STYLE に WS_VISIBLE の無い様式を書くと、WM_STYLECHANGING と WM_STYLECHANGED だけを送って隠れる。活性もフォーカスも残り、最後のエラーは変わらない。
- そのとき、前に得た DC の描ける範囲は見えていたときのまま残り、SetPixel も GetPixel も成功する。CS_CLASSDC のウィンドウへもう一度 GetDC を呼ぶか、SetWindowPos で置き直すと空になる。
- 隠れたまま活性のウィンドウへの SetWindowPos (0x24) は、WM_WINDOWPOSCHANGING、WM_NCCALCSIZE、WM_WINDOWPOSCHANGED だけを送る。どちらも替わらなければ 0x182F と 0x182F、位置だけなら 0x182D と 0x082D、大きさだけなら 0x182E と 0x102E、両方なら 0x182C と 0x2C (WM_WINDOWPOSCHANGED の SWP_NOZORDER は実行ごとに変わるので golden には書かない)。最後のエラーは、替わったときだけ送り終えてから 0 になる。
- その後の ShowWindow(SW_SHOWDEFAULT) は、活性化も WM_SIZE と WM_MOVE も送らない。WM_WINDOWPOSCHANGED の旗は初めて見せたときの 0x10001843 に 0x40000000 が足される。GetForegroundWindow は初めから終わりまで他のウィンドウを返す。
- 無いウィンドウ (壊したもの・NULL・知らない値) への ShowWindow は、どの指定 (0・1・5・9・10・99) でも FALSE と ERROR_INVALID_WINDOW_HANDLE (1400)。

## 様式ごとのシステムメニュー (guest/sysmenusingle.golden、808、2026-12-22、体験版 b502)

- 題名の欄のある親の無いウィンドウは、WS_SYSMENU があれば、WS_POPUP・WS_CLIPCHILDREN・太い枠・最小化と最大化のボタンによらず同じ 7 つの項目 (0xF120・0xF010・0xF000・0xF020・0xF030・区切り・0xF060)。無ければ NULL。どちらも最後のエラーは変えない。
- GetMenuState は区切りが 0x803、Windows の絵のある 0xF120・0xF020・0xF030・0xF060 が 0x20000000 を含む。EnableMenuItem (MF_GRAYED) は前の状態 0 を返し、絵の印はそのまま残る。

## 様式ごとのシステムメニュー・GetMonitorInfoW・大きさを変えた後の ShowWindow (guest/sysmenustyle・monitorw・showsized.golden、808、2026-12-21、体験版 9e38)

- GetSystemMenu(FALSE) は WS_SYSMENU の有無だけで決まる: 題名の欄のある重なるウィンドウとポップアップの、WS_THICKFRAME・WS_MINIMIZEBOX・WS_MAXIMIZEBOX の 8 通りのどれでも同じ 7 つの項目と状態。WS_SYSMENU が無ければ NULL。最後のエラーは変えない。
- GetMonitorInfoW は cbSize 40 と 104 だけを受ける。A 版の 72 は ERROR_INVALID_PARAMETER。104 の装置名は NUL まで書き、後ろは変えない。
- SetWindowPos で活性になった隠れたウィンドウの ShowWindow(SW_SHOWDEFAULT) は SW_SHOW と同じ列で、活性化のメッセージは来ない。

## 欄より長い文字の入力欄と、見えるウィンドウの列挙・停止 (guest/wizlong.ja-golden、808、2026-12-22、体験版 c02c)

wizedit と同じ欄に、幅が書式の長方形の前後の文字を入れて全てを選ぶ。3 回とも同じ、終了コード 42。

- EM_SETSEL (0, -1) は、文字の右の端が書式の右の端を越えれば、越えた分だけ文字を左へ送る。送る量が替わったときだけ、最後のエラーを 0 にして
  WM_CTLCOLOREDIT を送り、その場で描き直す。挿入点の x は書式の右の端の 1 内側まで。EM_POSFROMCHAR は送った分を引いた 16 ビットの値。
- HideCaret と ShowCaret は挿入点の持ち主へは TRUE、他の欄へは FALSE で、どちらも最後のエラーを変えない。
- EnumThreadWindows は Z 順で、隠れた持ち主はフォームのすぐ後ろ (見せただけで前へ出していないフォームならすぐ前)、一番後ろに IME のための
  隠れた止まったウィンドウが二つ。無いスレッドの番号は TRUE で ERROR_INVALID_PARAMETER、呼び返しが 0 なら FALSE。
- 見える最上位のウィンドウの EnableWindow (FALSE) は WM_CANCELMODE と WM_ENABLE (0) を送り、活性もフォーカスも変えない。
- 描き終えたフォームを SetWindowPos (HWND_TOP, 3) で隠れた持ち主の下から前へ出すと、WM_WINDOWPOSCHANGING の列の後は
  WM_WINDOWPOSCHANGED (0x1803) だけで、何も描き直さない (wizshow はまだ描いていないフォームなので描き直した)。

## 求める版が 4.0 の実行ファイルの、大きさ 0 で作ったウィンドウ (guest/widewin400.golden、CI の Windows、2026-12-22、体験版 9e38)

- 題名の欄のあるウィンドウの最小の大きさは 136x39 のままで枠だけが細いので、クライアントは 130x10 になる (6.0 からは 120x0)。
- その隠れたウィンドウへの SetWindowPos (SWP_NOZORDER | SWP_FRAMECHANGED) は、クライアントの大きさが 0 のとき (widewin) と同じ順のメッセージを送り、隠れたまま活性になる。

## 活性にしてから初めて Z 順を渡す呼び出し (guest/drawbar.golden・swpfirst.golden・swpmenu.golden、CI の Windows、2026-12-22、体験版 4025)

- SetWindowPos が隠れたウィンドウを活性にすると、スレッドの IME のウィンドウ (クラス "IME"、持ち主はそのウィンドウ) と "MSCTFIME UI" ができて、前から "IME"・"MSCTFIME UI"・ウィンドウの順に並ぶ。
- 次に Z 順を渡す SetWindowPos か ShowWindow は "IME" を持ち主のすぐ前へ移すので、WM_WINDOWPOSCHANGED に SWP_NOZORDER が付かない (0x809・0x100a・0x10001843)。その後は付く (0x80d・0x100e・0x10001847)。
- 長方形が変わらない SetWindowPos (旗 0 か 0x13) は WM_WINDOWPOSCHANGING だけを送るが、並べ直しは済む。
## 灰色と無効の最上段の項目 (guest/graybar.golden、CI、2026-12-22)

- 資源の GRAYED は 1、INACTIVE は 2、両方は 3 として GetMenuState に現れる。WM_UAHMEASUREMENUITEM の語と並べた長方形は、印の無い項目と同じ。

## 版 6 のクラスを初めて問う GetClassInfoA の最後のエラー (guest/clsinit・clsrich・ctltwo.golden、808、2026-12-22、体験版 c02c)

Common-Controls 6 の manifest のあるプロセスだけの規則。同じクラスを二度目に問うときは変えない。

- プロセスで最初に問うクラスは 0、他のクラスは ERROR_CLASS_DOES_NOT_EXIST (0x583)。どちらも在ると答える。InitCommonControls の後でも、無いクラスを先に問うても同じ。
- riched20.dll を読み込んでいれば、最初のクラスは ERROR_MOD_NOT_FOUND (0x7E)。RichEdit20A を問うこと、棒の無い RichEdit20A を作ること、題名の欄のあるウィンドウを作ること、PeekMessageA では変わらない (clsrich の 12 通りの組)。
- 縦の棒のある RichEdit20A (様式 0x44200844、拡張様式 0 と、様式 0x44210844、拡張様式 0x200) を作った後は、最初のクラスから 0x583。様式 0x44010000、拡張様式 0x200 では 0x7E のまま。

## 版 6 のクラスを初めて問うときの最後のエラー (808、2026-12-22)

- プロセスで最初に問うた版 6 のクラスの GetClassInfoA の最後のエラーは、見えるウィンドウが前に活性になってフォーカスを受けていれば ERROR_MOD_NOT_FOUND (0x7e)、フォーカスを受けたことが無ければ 0。隠れたウィンドウ・SW_SHOWNOACTIVATE・フォントやブラシを作っただけでは 0 のまま。

## 生の入力の配達 (guest/rawmsg.golden、808、2026-12-22、体験版 35b2)

- 登録したプロセスのウィンドウが前面なら、機器の出来事ごとに WM_INPUT が、同じ出来事の普通のメッセージの前に入る。受け手は登録の
  ウィンドウ、NULL ならフォーカスのウィンドウ。カーソルがウィンドウの外でも届く。旗 RIDEV_NOLEGACY なら普通のメッセージは入らない。
- メッセージの位置は動く前のカーソル。続く動きの WM_MOUSEMOVE は一つに重なるが、WM_INPUT は重ならない。
- SetCursorPos と、KEYEVENTF_UNICODE の文字は WM_INPUT にならない。SendInput の入力の機器のハンドルは 0。

## 生の入力の関数 (guest/rawinput.golden、808、2026-12-22、体験版 35b2)

- 成功は最後のエラーを変えない。失敗した登録は何も変えない。
- WM_INPUT のハンドルは、取り除いてから次のメッセージを取り除くまで使える。使えないハンドルは ERROR_INVALID_HANDLE で、入れ物の
  ある問い合わせでは大きさに 8 (64 ビットの見出しとの差) を足す。足りない大きさは ERROR_INSUFFICIENT_BUFFER で、要る大きさに
  8 を足した値を書く。

## 画面いっぱいに広げる (guest/fullwin.golden、CI の Windows、2026-12-22、体験版 2199)

- メニューのあるウィンドウを初めて見せる SW_SHOWDEFAULT: 題名の欄のアイコンは WM_NCACTIVATE の既定の処理が、初めの WM_UAHINITMENU の後に尋ねる (見せるところでも。後の様式の変化では尋ねない)。
- ImmAssociateContext で入力文脈を外したウィンドウは、WM_SETFOCUS で 6 になった最後のエラーが WM_NCPAINT の初めの WM_UAHDRAWMENUITEM まで残る。
- SetForegroundWindow の答えは前面を奪えるかで変わる (808 は 1、CI は 0。どちらもメッセージは送らない) ので golden に入れない。

- 見える、題名の欄とメニューのあるウィンドウの SetWindowLongA(GWL_STYLE) で WS_POPUP を足す・外す: WM_STYLECHANGING と WM_STYLECHANGED だけを送り、WM_STYLECHANGED の既定の処理が WM_UAHINITMENU を送る。最後のエラーは変えない。
- SetWindowLongA(GWL_EXSTYLE) で WS_EX_TOPMOST を足しても拡張様式は変わらない。WM_STYLECHANGING の後の値は足した値、WM_STYLECHANGED の後の値は今の値。
- ChangeDisplaySettingsA (今と同じ大きさ、CDS_FULLSCREEN) は WM_DISPLAYCHANGE (wParam 32) を送って 0、最後のエラーは 0。ChangeDisplaySettingsA(NULL, 0) は何も送らずに 0、最後のエラーは変えない。
- 見えるウィンドウの MoveWindow で広げると WM_WINDOWPOSCHANGING (0x14)・WM_NCCALCSIZE・WM_NCPAINT (領域)・WM_ERASEBKGND・WM_WINDOWPOSCHANGED (0x14)・WM_UAHINITMENU。前のクライアントの画素は残る。同じ長方形なら WM_WINDOWPOSCHANGING だけ。
- 枠が画面の外にあるウィンドウの DrawMenuBar は WM_NCPAINT も WM_ERASEBKGND も送らず、WM_WINDOWPOSCHANGED の旗は 0x1837。

## 画面のカーソルの様子 GetCursorInfo (guest/cursorinfo.ja-golden、マウスの無い 808、2026-12-22、体験版 47d8)

- cbSize が 20 でなければ (0・19・21・24) FALSE と ERROR_INVALID_PARAMETER で、構造体に触れない。NULL は FALSE と ERROR_NOACCESS で、例外にならない。
- 成功は TRUE で、最後のエラーを変えない。cbSize は 0 に書き換わる。位置は GetCursorPos と同じ。
- カーソルの下が自分の見えるウィンドウで、スレッドの表示の数 (ShowCursor) が 0 以上のときだけ flags が 1 で hCursor が今のカーソル。数が負か、下に自分のウィンドウが無ければ (数が 0 以上でも) flags は 0 で hCursor は NULL。CURSOR_SUPPRESSED (2) は出なかった。

## 画面の外で準備してから見せるポップアップ (guest/bgiwin.golden、808、2026-12-21、体験版 47d8)

- 様式 0x80CA0000・拡張の様式 WS_EX_APPWINDOW のポップアップの枠は WS_EX_APPWINDOW の無いものと同じ。覚える拡張の様式は 0x40100。
- LoadImageA(モジュール, 101, IMAGE_ICON, 16, 16, LR_SHARED) は最後のエラーを 0 にし、二度目も同じハンドル。同じ番号の LoadIconA とは違うハンドル。
- WM_SETICON (ICON_SMALL) は前のアイコン (無ければ 0) を返し、最後のエラーを変えない。その後の題名の欄のアイコンの問いは ICON_SMALL2 の一つだけ。
- 隠れたウィンドウの SetWindowPos(HWND_NOTOPMOST, 0x2000, 0x1800, 0, 0, 0x559): WM_WINDOWPOSCHANGED (0x10000D59。既定の処理が WM_MOVE だけを送る)、WM_GETICON (2)。活性にならず、WM_PAINT も来ない。0x59B で隠すと WM_WINDOWPOSCHANGED (0x1D9B) だけ。
- SetWindowLongA(GWL_STYLE) で WS_VISIBLE を足すと、WM_STYLECHANGING (書いた値)・WM_STYLECHANGED (WS_CLIPSIBLINGS を足した値) だけで見えるようになる。最後のエラーは変えず、アイコンも尋ねない。
- 今と同じ大きさの SetWindowPos(HWND_NOTOPMOST, 0, 0, 0x330, 0x27F, 0x10A): WM_WINDOWPOSCHANGING (0x10A)、Z 順の WM_WINDOWPOSCHANGING (3)、WM_ACTIVATEAPP、WM_NCACTIVATE (0)、WM_ACTIVATE (フォーカス) で活性になり、前面は他のアプリのまま。WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED は来ない。もう一度呼ぶと WM_WINDOWPOSCHANGING だけ。
- 活性のまま違う大きさの SetWindowPos(HWND_NOTOPMOST, 0, 0, 0x410 か 0x330, 0x267, 0x10A) (guest/bgigrow.golden、2026-12-22): 左上は動かず、WM_WINDOWPOSCHANGING (0x10A)、WM_NCCALCSIZE (wParam 1、旗 0x190E)、WM_WINDOWPOSCHANGED (0x110A。既定の処理が WM_SIZE だけを送る)。幅が画面より広くても WM_GETMINMAXINFO は来ず、大きさも収めない。描き直しは求めない。広げるときも狭めるときも同じ。
- 前面を取れるかは利用者の最後の入力で決まる。golden は 808 (2026-12-22) と CI の Windows で同じ、取れない場合。2026-12-21 の 808 は取れて、そのときは foreground が 1、WM_NCACTIVATE の wParam が 1 で、壊すときに WM_NCACTIVATE (0)・WM_ACTIVATE (0)・WM_ACTIVATEAPP (0)・WM_KILLFOCUS が加わるだけで、他の行は同じ。
- 活性のままの SetWindowPos(NULL, 100, 65, 0, 0, 0x25): WM_WINDOWPOSCHANGING、WM_NCCALCSIZE (wParam 1、旗 0x1825)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (WM_MOVE)。クライアントの全体が更新の領域に残る。
- 上の SetWindowPos はどれも初めに最後のエラーを 0 にする。見える活性のウィンドウの ShowWindow(SW_SHOWNORMAL) は、他のアプリが前面でも前面にせず 0x18 を返し、何も送らず、最後のエラーを変えない。
- シェルは見せた WS_EX_APPWINDOW のウィンドウへ登録したメッセージ (TaskbarButtonCreated) を後から投函する。シェルの有無で決まるので golden から外した。

## 画面の大きさを 1280x720 に替える (guest/screenhd.golden、CI の Windows、2026-12-21)

- ウィンドウの無いプロセスの ChangeDisplaySettingsA は最後のエラーを変えない。一覧に無い大きさは -2。大きさが変わるとカーソルは新しい画面の中央へ動く。
- GetSystemMetrics・GetDeviceCaps・SPI_GETWORKAREA・画面の長方形は大きさの差だけ動く。他の番号は 1024x768 と同じ。

## 画面の点の下のウィンドウ WindowFromPoint と、子の EnableWindow (guest/frompoint.golden、808、2026-12-22、体験版 c02c)

- 点を含む、見えて止めていないウィンドウを、奥の子から、兄弟は手前から順に WM_NCHITTEST (wParam 0、lParam は画面の点) で尋ねる。隠れた子と止めた (WS_DISABLED) 子は尋ねず、その下のウィンドウを尋ねる。
- HTTRANSPARENT (-1) の答えなら、下の兄弟、次に親を尋ねる。他の答えなら、そのウィンドウを返す。STATIC は SS_NOTIFY があれば HTCLIENT、無ければ HTTRANSPARENT。BUTTON は HTCLIENT。
- どのモニターにも無い点は、何も尋ねずに NULL。どの呼び出しも最後のエラーを変えない。
- 子の EnableWindow (FALSE) は WM_CANCELMODE・WM_ENABLE (0)。もう止まっている子に同じ呼び出しをすると WM_CANCELMODE だけを送って TRUE。EnableWindow (TRUE) は WM_ENABLE (1) だけで、もう動いていれば何も送らない。

## 画面の装置の列挙 (guest/enumdev.golden、CI の windows-2025、2026-12-22、体験版 113f)

- EnumDisplayDevicesA・W は cb を読み (読めなければそこの access violation)、cb の後から cb バイト目までを前から 0 にし (書けない番地に当たればそこの access violation。その前までは 0)、装置の名を読み、見つかれば欄を埋める。cb と最後のエラーは変えない。cb が 4 以下なら何も書かずに答えだけを返す。
- A 版は cb に全部が収まる欄だけを埋め (欄の終わりは 36・164・168・296・424)、残りは 0。W 版は 840 バイトの構造体を cb で切って写す。
- W 版は cb が 844 を超えて成功すると、844 バイト目から後ろに初期化していないスタックの中身を写す (走らせるたびに違う) ので、sake は断る。失敗すれば 0 のまま。
- 画面の装置もモニターも番号 0 の一つだけ。モニターの名 (`\\.\DISPLAY1\Monitor0`)・空の名・知らない名は FALSE。{…} の中の番号は機械ごとに違うので golden では `*`。

## 画面の設定 (guest/screen.golden、CI の Windows、体験版 4907)

- ENUM_REGISTRY_SETTINGS は ENUM_CURRENT_SETTINGS と同じ値。装置名は `\\.\DISPLAY1` (大文字と小文字は同じ) が NULL と同じ
- 無い装置名・空の名前・`DISPLAY1`・終わりを越えた番号は FALSE で、最後のエラーを変えず、dmSize (124) と dmDriverExtra (0) だけを書く

## 登録したメッセージの取り出しと最後のエラー (guest/takeerr.golden、808、2026-12-22、3 回同じ、体験版 47d8)

- 番号が 0xC000 から 0xFFFF の投函を取り除く (PM_REMOVE か GetMessage。A も W も、ウィンドウ宛てもスレッド宛ても) と、最後のエラーは 0 になる。
  覗くだけ、配るだけ、他の番号では変わらない。

## 米国の配列のキーの名前・字を打つキー・VK_PACKET (guest/keynames・keypacket.golden、CI の Windows、2026-12-22)

- MapVirtualKey の A・W・Ex は同じ答え。種類 2 で文字の無いキーと、5 以上の種類は、最後のエラーを ERROR_INVALID_PARAMETER にする。種類 0・1・3・4 は対応が無くても最後のエラーを変えない。
- 種類 0 は前置きの無い走査コードだが、Pause (E1 1D) だけは 0。種類 4 は 0xE11D。
- ToUnicode・ToAscii は仮想キーの下位のバイトと走査コードの 0x8000 だけを見る。仮想キーの下位の語が VK_PACKET のときは、走査コードの下位のバイトが 0 なら文字 0 で 1 を返し (Ctrl と Alt を押していても)、他は 0 を返す。仮想キーの上位の語の文字は使わない。
- GetKeyNameTextA は名前が無くても大きさが 0 でも終わりの 0 を書き、GetKeyNameTextW は書かない。負の大きさの最後のエラーも違う (A の -1 は 8、W は 998)。
- ActivateKeyboardLayout は、入れてある配列が一つなら焦点のあるウィンドウにも WM_INPUTLANGCHANGE を送らない。入れていない配列 (日本語の 0x04110411 など) は最後のエラーを変えずに 0。

## 自分のクラスのダイアログの上のコントロール (guest/bootdlg.golden・ctlpaint.golden、CI の Windows、2026-12-21、体験版 2037)

- 作成: STATIC と BUTTON の子は渡した様式のまま (拡張の様式 0)。プロセスでそのクラスの最初のウィンドウなら最後のエラーが 0 になり、他は変わらない。できた後で親へ WM_PARENTNOTIFY (下位 WM_CREATE、上位は番号)。壊すときも忘れる前に WM_PARENTNOTIFY (WM_DESTROY)。
- プロセスで最初に、WM_CREATE の中で子を作ったウィンドウの CreateWindowExA は、戻るときに最後のエラーを 0 にする。二つ目からと、子の無いウィンドウは変えない (guest/createend.golden・createkids.golden)。
- DefDlgProcA はダイアログでなくても DLGWINDOWEXTRA (30) の欄のあるクラスで使える。WM_GETFONT・WM_GETDLGCODE・WM_PARENTNOTIFY・WM_ACTIVATE は 0。WM_ERASEBKGND は自分へ WM_CTLCOLORDLG を送って答えのブラシで塗る。
- WM_CTLCOLOR* の既定は最後のエラーを変えず、文字 COLOR_WINDOWTEXT、背景は Edit と ListBox (0x133・0x134) が COLOR_WINDOW、他が COLOR_3DFACE で、その色のシステムのブラシ (DeleteObject は TRUE だが消えない)。WM_CTLCOLORSCROLLBAR (0x137) だけは文字 COLOR_3DFACE・背景 COLOR_BTNHIGHLIGHT で点の模様のブラシ (画素は測っていない)。
- 描く前の DC: STATIC は WM_SETFONT のフォントを選び済み、BUTTON はシステムのフォントのまま、どちらも文字 0・背景 0xFFFFFF・OPAQUE。
- 絵の寸法は crates/sake-user32/src/control/look.rs の説明の通り。チェックボックスの文字の左端は字の幅 6 のフォントで 18、8 のフォントで 19。
- 最後のエラー: 押しボタンの描き直しの後は 0、チェックボックスは変えない。フォーカスを失うボタンは描き直した上で更新の領域に入る。
- SetFocus を WM_CREATE の中で隠れた窓の子に置くと、窓は前面にならないまま活性になる (WM_WINDOWPOSCHANGING (旗 3)・WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE)。戻った後の最後のエラーは 6。
- IsDialogMessageA は宛先が NULL のメッセージ (WM_QUIT) には、窓を壊した後でも 0 で最後のエラーを変えない。

### マウスとキー (CI の Windows で SendInput から動かして測った。2026-12-21)

- WM_SETCURSOR の既定の処理は、lParam の上の 16 ビット (メッセージ) が 0 なら HTCLIENT でもクラスのカーソルを使わず IDC_ARROW にして 0。WM_MOUSEMOVE と WM_LBUTTONDOWN ならクラスのカーソル、無ければ今のまま。最後のエラーは変えない (classcur.golden)。
- STATIC は透けている: WM_NCHITTEST と WM_SETCURSOR と WM_MOUSEMOVE は親へ行く。ボタンの上では WM_SETCURSOR (wParam は子、0x02000001) だけが親へ行き、WM_MOUSEMOVE は子へ行く。
- 前面の後ろの活性の窓のボタンを押すと、WM_NCACTIVATE (1)、WM_WINDOWPOSCHANGING (旗 3)、WM_PARENTNOTIFY (WM_LBUTTONDOWN、親の座標)、WM_MOUSEACTIVATE (0x02010001)、WM_SETCURSOR (0x02010001) の順に親へ届き、窓が前面になる。
- WM_LBUTTONDOWN を IsDialogMessageA に渡すと、前のフォーカスが押しボタンで新しい方がそうでなければ DM_GETDEFID を送り、最後のエラーを 0 にして、フォーカスを移して押す。
- BM_GETSTATE は印 (1)・押している (4)・フォーカス (8)・捕まえている間の 0x60 の和。捕まえている間に外へ出ると放した形、戻ると押した形に描き直す。放すと WM_COMMAND を送り、カーソルの位置の WM_SETCURSOR と WM_MOUSEMOVE が続く。
- Tab はフォーカスを移し (最後のエラー 0)、押しボタンから他へ移るときは後で DM_GETDEFID を送る。Space は押すと押した形、放すと WM_COMMAND。押しボタンの上の Enter は WM_COMMAND (番号、ボタン)、Escape は WM_COMMAND (2、NULL)。どれも IsDialogMessageA は TRUE。
- 順を手続きを替えて全て記録したもの (guest/dlgspy.golden、CI の Windows、2026-12-22):
  - 放すと、押した形なら BM_SETSTATE (0)、自動のチェックボックスなら BM_SETCHECK (逆の印)、捕まえをやめて WM_CAPTURECHANGED (0)、親へ WM_COMMAND の順。二度押し (WM_LBUTTONDBLCLK) も押すのと同じ。点が外でも、動きが届く前に放せば押した形のままなので WM_COMMAND を送る。
  - SetCursorPos の動きは刻み一つだけ遅れて積まれる。直ぐ後に押すか放したボタンと WM_PAINT は動きより先に取り出される。動きの宛先と MK_* は積むときの状態で決まる。
  - 押したコントロールへ既定の押しボタンを移してから WM_LBUTTONDOWN を配る。移し方は、移す先と元の WM_GETDLGCODE を聞き、どちらかが押しボタンなら、移す先から子を一周して既定のものを BM_SETSTYLE で既定でなくする。移す先が既定でない押しボタンなら BM_SETSTYLE で既定にし、他は DM_GETDEFID を送る。
  - キーは、フォーカスのコントロールへ WM_GETDLGCODE に仮想キーと MSG を渡して聞く。Tab と Shift + Tab は WS_TABSTOP のコントロールへ、並びの端で折り返す。矢印は WS_GROUP で区切った組の中を回り (並びの端も越える)、移す間だけ押しボタンに BM_SETDONTCLICK を立てる。移す先の候補が静的なコントロールなら移さない。
  - Enter は、フォーカスが既定の押しボタンならその WM_COMMAND、他は DM_GETDEFID の番号 (無ければ IDOK) の WM_COMMAND。

## 装置名と登録の設定の EnumDisplaySettingsA (guest/screendev.golden、808、2026-12-22、3 回同じ、体験版 35b2)

- 答えに依らず、まず dmSize を 124、dmDriverExtra を 0 にする (渡した 156 と 4 が、番号の無いときも装置の無いときも変わる)。
- 装置名は NULL と `\\.\DISPLAY1` (大文字と小文字は区別しない) だけが通る。空・`DISPLAY1`・後ろに空白・モニターの名前・無い番号は FALSE。
- ENUM_REGISTRY_SETTINGS は (画面を切り替えていなければ) 今の設定と同じ。0xFFFFFFFD は名前・版・ビット数が無く、大きさと 64 Hz だけの設定 (dmFields 0x580000)。
- dmDeviceName は今の設定が CDD、番号の順の設定が cdd で、終端の後ろは書かない。dmSpecVersion と dmDriverVersion は 0x0401。dmPosition から dmFormName の
  先頭の一バイトまでは 0。dmLogPixels は書かない。

## 見える VCL のフォームのメニューの行・子・点の下のウィンドウ (guest/formshow・formstay・formbare・flatform.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 手続きが WM_WINDOWPOSCHANGING の WINDOWPOS に SWP_NOMOVE を足せば今の左上を、SWP_NOSIZE を足せば今の大きさを保つ。両方を足せば何も変わらず、
  WM_WINDOWPOSCHANGED も来ない。
- 見えるウィンドウの大きさを変える列の旗には SWP_NOREDRAW が付かない。隠れたウィンドウには付く。
- もう見えて活性の持ち主つきのウィンドウへの ShowWindow(SW_SHOWNORMAL) は何も送らず、最後のエラーも変えない。
- クライアントを覆う子のあるフォームにも WM_PAINT は来るが、rcPaint は空である (WS_CLIPCHILDREN が子の下を除く)。
- 描き直しを待つ領域はクライアントと共に動く。縮んだクライアントやウィンドウの外に残っても、枠と共に描かせる。
- 子の枠の描き直しの領域は、全ての先祖のクライアントとの重なりになる。縮んだ親の外の、子の前の枠は描かせない。
- WindowFromPoint は、点の下の見える子へ降りて尋ね、止めた子 (WS_DISABLED) は飛ばす。子の枠の点も手続きに尋ねる。子が HTTRANSPARENT を答えると
  親へ尋ね直す。大きさを変える枠では、手続きに尋ねない題名の欄の内側が右へ 1 画素広く、題名の欄の左右は尋ねる。
- EnableWindow は、ゲストのクラスの子にもコントロールと同じ列 (止めるときは WM_CANCELMODE と WM_ENABLE、動かすときは WM_ENABLE) を送る。
- GetUpdateRect は、待ちの領域を囲む長方形をクライアントの座標で書いて TRUE、待ちが無ければ四つの 0 を書いて FALSE を返し、最後のエラーは変えない。

## 見えるウィザードのページを替える (guest/wiznext・wizcues.ja-golden、808、2026-12-22、体験版 c02c)

- 隠れた子の SetWindowPos (NULL、SWP_NOSIZE | SWP_NOMOVE) は、WM_WINDOWPOSCHANGING の後に WM_CHILDACTIVATE (0, 0) を送り、並びが替わったときだけ WM_WINDOWPOSCHANGED (0x180b) を送る。
- WS_CLIPCHILDREN の見えるフォームの中で子を見せる (0x57) と、子と、中の見える子孫へ、親から順に WM_NCPAINT (1) と WM_ERASEBKGND を送ってから、子へ WM_WINDOWPOSCHANGED (0x1857)。全てを覆われた子孫にも送り、その DC の切り取りは空。フォームは描き直さない。
- 上の兄弟に全て覆われた子を隠す (0x97) と、WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED (0x1897) だけ。
- 見えている STATIC の WM_SETTEXT は、その場で全体を描く。更新の領域は変えず、最後のエラーは 0。SS_LEFTNOWORDWRAP は折り返さず、改行だけで行を分ける。
- UIS_INITIALIZE は、最後の入力がキーボードなら点線と下線を現し (0x30002)、他は隠す (0x30001)。もうその状態なら何も送らない。マウスを動かすと、最後の入力はキーボードでなくなる。
- 現す WM_UPDATEUISTATE を受けた見えるボタンは、WM_CTLCOLORBTN を二度 (フォントを選ぶ前と後) 送り、背景も面も描かずに、知らせと文字の後、点線を排他的論理和で引く。前の点線が残っていれば消える。隠す WM_UPDATEUISTATE は何も描かない。
- 点線と下線を隠していないボタンの NM_CUSTOMDRAW の状態には 0x200 (CDIS_SHOWKEYBOARDCUES) が立つ。

## 見えるウィンドウの SetScrollInfo (guest/wizbar.golden、808、2026-12-22、体験版 c02c)

- 見える、バーの無いウィンドウに SIF_ALL でバーの要らない範囲を置くと、隠れたウィンドウと同じ値を返し、何も送らず、描き直しも求めない。

## 見えるウィンドウの枠を変える SetWindowPos と重なりの先頭 (guest/reframeshown.golden、CI の windows-2025、2026-12-22、体験版 113f)

- 見えて活性のウィンドウの 0x233 は、WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の間に WM_NCPAINT (画面に見える枠と、描き直しを待つ領域) と WM_ERASEBKGND (DC は待つ領域だけに描ける。待つ領域が無くても送る) を送る。InvalidateRect が消去を求めていなくても、待つ領域は背景で消える。クライアントの他の画素は残り、WM_PAINT は後で来る。最後のエラーは変えない。
- HWND_TOP は、もう先頭にあるウィンドウには SWP_NOZORDER が付く。既定の IME のウィンドウは、スレッドで最初の最上位のウィンドウを持ち主にして、そのすぐ上にある。SWP_NOOWNERZORDER なら、ウィンドウだけがその上へ出る。付けなければ組ごと動くので、持ち主は IME のウィンドウの下になり、もう一度呼んでも SWP_NOZORDER は付かない。作る・見せる・活性にするときも組ごと動く。二つ目のウィンドウは組にならない。
- 0x33 が最後のエラーを 0 にするのは、組のあるウィンドウだけ。
- golden は前面を取れた実行の記録。初めに input が前面を取った後の CI の実機では、見せても前面にならず (WM_NCACTIVATE は 0)、その間の HWND_TOP などに SWP_NOZORDER が付く (guest/windows-2025/movequiet.diff・reframeshown.diff)。

## 見えるフォームの移動と大きさの変更・WindowFromPoint (guest/formmove・qlieform.golden、808、2026-12-22、体験版 b502)

- SetWindowPos (SWP_NOZORDER と SWP_NOACTIVATE、それに SWP_NOMOVE): WM_WINDOWPOSCHANGING の後、長方形が同じなら終わり、最後のエラーは変えない。変われば最後のエラーは 0。
- 大きさが変われば WM_NCCALCSIZE (1)・WM_NCPAINT (領域)・WM_ERASEBKGND・WM_WINDOWPOSCHANGED。描いてある画素はクライアントの左上をそろえて運ばれ、描き直さない。広がった所と、待っていた領域が新しい更新の領域。WM_NCPAINT の領域は、前と後のウィンドウの和から描いてある所を除いたもの (画面の座標)。
- 位置だけなら WM_NCCALCSIZE は無い。待つ領域があるときだけ WM_NCPAINT と WM_ERASEBKGND を送る。WM_ERASEBKGND の DC は更新の領域だけに描ける。
- WindowFromPoint は点の下のウィンドウへ WM_NCHITTEST (wParam 0) を送り、HTTRANSPARENT なら下のウィンドウ、他はどの答えでもそのウィンドウ。題名の欄の内側 (左右と上から 8 より内) では尋ねない。最後のエラーは変えない。
- CI の実機 (Windows Server 2025) は前面を取れない: GetForegroundWindow と WindowFromPoint が自分のウィンドウでなく、WM_NCACTIVATE は 0 で、壊すときの非活性化のメッセージが来ない。他の行は 808 と同じ (guest/windows-2025/qlieform.diff・qliebars.diff)。点の下のウィンドウを尋ねるゲスト (formmove・formedge・formstay) は、最前面のフォームを作って測るので、CI の実機でも 808 と全ての行が同じ。

## 見えるポップアップの SetWindowPos (SWP_NOZORDER) (guest/swpmove.golden、808、2026-12-21、体験版 f5b8)

- ShowWindow(SW_SHOWDEFAULT) で見せた大きさ 0 の題名の欄のあるポップアップ (0x82CA0000) に SetWindowPos(NULL, 0x6d, 0x3a, 0x326, 0x275, SWP_NOZORDER): WM_WINDOWPOSCHANGING (渡した値、旗 4、後ろの窓 NULL。既定の処理はポップアップなので WM_GETMINMAXINFO を送らない)、WM_NCCALCSIZE (wParam 1、最初の長方形は新しい長方形)、WM_NCPAINT (wParam 1、lParam 0)、WM_ERASEBKGND (黒いブラシで 1)、WM_WINDOWPOSCHANGED (同じ値・旗 4。既定の処理が WM_MOVE (クライアントの左上) と WM_SIZE を送る) の順。
- 送る間の最後のエラーは呼ぶ前の値のまま。返すのは TRUE で、返った後の最後のエラーは 0。後に WM_PAINT が一つ来る (消去は済んでいるので WM_ERASEBKGND は来ない)。
- WM_PAINT を取り出した後に同じ引数でもう一度 (pos2・pos3。今の長方形と同じ) 呼ぶと WM_WINDOWPOSCHANGING (同じ値、旗 4) だけを送って TRUE。最後のエラーは呼ぶ前の値のまま (0 にしない)。
- 808 では WM_SETFOCUS の入口のエラーが 2 (IME の違い)。golden は CI の形 (6) に置き換えた。

## 見えるポップアップのシステムメニュー (guest/sysmenuvis.golden、808、2026-12-21、体験版 c02c)

- WS_VISIBLE で作った題名の欄のあるポップアップ (様式 0x94CA0000) でも、GetSystemMenu(FALSE) と DeleteMenu(MF_BYCOMMAND) は隠れたポップアップ (guest/delphiapp.golden) と同じ。2 回とも同じハンドル、7 項目 (F120・F010・F000・F020・F030・区切り・F060、状態 0x20000000・0・0・0x20000000・0x20000000・0x803・0x20000000)、SC_MAXIMIZE・SC_SIZE・SC_MOVE を消すとどれも TRUE で 4 項目。メッセージは来ず、最後のエラーは変えない。
- 3 回とも同じ (sha256 4E524A66…、4620 バイト)。golden は CI の形で、808 の出力は WM_IME_NOTIFY の 4 行を除き WM_SETFOCUS のエラーを 2 にしたものとバイトまで一致する。

## 見えるポップアップへの SW_RESTORE (guest/showrestore.golden、808、2026-12-21、体験版 c02c)

- WS_VISIBLE で作った題名の欄・システムメニュー・最小化のボタンのある大きさ 0 のポップアップ (様式 0x94CA0000) への ShowWindow(SW_RESTORE) は、2 回とも手続きへメッセージを 1 つも送らず 0x18 を返し、最後のエラーを変えない (1234 のまま)。後に投函されるメッセージも無い。見える・前面でない・フォーカスはそのウィンドウのまま、長方形も変わらない。
- 3 回とも同じ (sha256 108A43CF…、3947 バイト)。golden は createvis と同じく CI の形で、808 の出力は golden から WM_IME_NOTIFY の 4 行を除き WM_SETFOCUS のエラーを 2 にしたものとバイトまで一致する。

## 見えるポップアップへの ShowWindow(SW_SHOW) (guest/showagain.golden、808、2026-12-21、体験版 c02c)

- WS_VISIBLE で作った大きさ 0 の題名つきポップアップ (0x94CA0000) に SW_RESTORE を 1 回呼んだ後の SW_SHOW: 2 回とも何も送らず、取り出すメッセージも無く、最後のエラーを変えず 0x18。
- 808 の出力 (sha256 424FE81E…、3982 バイト) を CI の形 (WM_IME_NOTIFY の行・WM_SETFOCUS の入りのエラー 0) に直したものが golden。windows-2025 の差分は showrestore と同じ形。

## 見える文章の欄 (guest/wizrich・wizlines.ja-golden、808、2026-12-22、体験版 c02c)

RichEdit20A (版 6 の manifest、MS PGothic の 12 ピクセル) を受け継いだ、読むだけの欄。3 回とも同じ、終了コード 42。

- 行の幅は、クライアントの左右を 1 ずつ除いた幅。行の終わりの空白は幅に数えない。段落の終わりは CR LF か、一つだけの CR か LF で、最後の終わりの後にも空の行が一つある。
- 行の高さは 12。ASCII でない文字のある最初の行からは 16 (文字は 2 だけ下) で、最後の空の行は 12 のまま。日本語の文書を読んだ欄にまた読ませると、全ての行が 16。
- 文書の高さがクライアントの高さ以上なら縦の棒が出る。範囲は 0 から高さ、ページはクライアントの高さ - 1。棒の左の端の一列は COLOR_WINDOW、残りは F0F0F0 で、つまみは 2 ピクセルの細い線。
- 行の分け方 (212 通り) は wizlines の表の通り: 空白とハイフンの後と、かなと漢字の前後で分ける。読点・句点・閉じ括弧・小さなかな・長音・° ℃ ％ は行の頭に来ず、開き括弧は行の終わりに来ない。`)` と `!` の後の英数字は分け、`; , . / :` の後は分けない。タブは後ろのかなと漢字と離れない。
- WM_SETFOCUS と WM_KILLFOCUS は欄を描き直さない。WM_GETDLGCODE は 0x8F、Enter の WM_KEYUP は 0。
- ボタンの BM_SETSTYLE (種類、1) は、WM_STYLECHANGING・WM_STYLECHANGED を送って 0 を返し、全体を描き直す。WM_GETDLGCODE は既定のボタンが 0x2010、他は 0x2020。

## 見える版 6 のボタンと文字を受け継いだコントロールを描く (guest/wizpaint・wizja.ja-golden、808、2026-12-22、体験版 c02c)

- WM_PAINT は、同じ組では親を子より、手前の子とその子孫を後ろの子より先に取り出す。
- ボタン: 描きためる DC に親の WM_ERASEBKGND と WM_PRINTCLIENT で背景を描かせ、WM_CTLCOLORBTN を送り、NM_CUSTOMDRAW (描く前の消去・描く前) を WM_NOTIFY で送り、WM_GETTEXTLENGTH・WM_GETTEXT で文字を尋ねて真ん中に書き、一度に写す。
- 文字: 親へ WM_CTLCOLORSTATIC を送り、返ったブラシで塗り、尋ねた文字を幅で折り返して書く。
- フォーカスが移ると、受けたボタンも失ったボタンも全体を描き直す (消去は求めない)。

## 見える複数行のメモ (guest/wizmemo.ja-golden、808、2026-12-22、体験版 c02c)

- 縦と横のスクロールバーのある読むだけの EDIT (ES_MULTILINE) は、文字が入り切る間は、棒を薄い色で描いて動かせなくする。
- EM_REPLACESEL は、挿入点の所へ文字を足して棒の範囲を置き直す。行は CR LF の組で分ける (一つだけの CR と LF は測っていない)。
- フォーカスを得ると縁の色が替わり、文字の地の色は、読むだけの欄なので WM_CTLCOLORSTATIC で尋ねる。

## 見えるメニューつきのポップアップの DrawMenuBar (guest/drawbar.golden、CI の Windows、2026-12-22、体験版 4025)

- WM_WINDOWPOSCHANGING (0x37)・WM_NCCALCSIZE (旗 0x1837)・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED (0x1837)・WM_UAHINITMENU の順で、TRUE。最後のエラーは WM_NCPAINT の初めの WM_UAHDRAWMENUITEM が 0 にする。
- WM_NCPAINT の wParam は、クライアントの全体がまだ描き直しを待っていれば 1、描き終えていれば枠だけの領域 (クライアントの点は入らない)。
- クライアントは描き直さない。WM_ERASEBKGND の DC は何も描けず、画素は残り、後の WM_PAINT も来ない。

## 見える親の中の子を見せる・隠す・壊す順 (808、2026-12-21。sake は断る)

golden には入れていない (他のプロセスに最後のエラーを書き換えられる)。測った順だけを残す。

- SW_SHOW: 子へ WM_SHOWWINDOW (1)・WM_WINDOWPOSCHANGING (0x57)、親へ WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED (0x1857)。0 を返す。最初の
  WM_PAINT の中で WM_NCPAINT (1) と WM_ERASEBKGND が来る。UpdateWindow(子) は親の更新の領域から子の下を除く。
- 隠すとき: WM_SHOWWINDOW (0)・WM_WINDOWPOSCHANGING (0x97)、親へ WM_ERASEBKGND、WM_WINDOWPOSCHANGED (0x1897)。0x18 を返し、親に WM_PAINT が来る。
- WS_VISIBLE の作成は WM_PARENTNOTIFY の後に見せる順、見える子の破棄は WM_PARENTNOTIFY の後に隠す順、その後に WM_DESTROY・WM_NCDESTROY。
## 見える親の中の子を見せる・隠す・壊す順 (guest/childshow・mcivideo.golden、2026-12-21)

最後のエラーは他のプロセスに書き換えられることがあるので golden では書かない。

- SW_SHOW: 子へ WM_SHOWWINDOW (1)・WM_WINDOWPOSCHANGING (0x57)、親へ WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED (0x1857)。0 を返す。最初の
  WM_PAINT の中で WM_NCPAINT (1) と WM_ERASEBKGND が来る。UpdateWindow(子) は親の更新の領域から子の下を除く。
- 隠すとき: WM_SHOWWINDOW (0)・WM_WINDOWPOSCHANGING (0x97)、親へ WM_ERASEBKGND、WM_WINDOWPOSCHANGED (0x1897)。0x18 を返し、親に WM_PAINT が来る。
- CI の実機 (Windows Server 2025) も同じ。前面を取れないので、親を壊すときの非活性の列 (WM_NCACTIVATE から WM_KILLFOCUS) だけが来ない
  (guest/windows-2025/childshow.diff・childlate.diff。ownedform・ownedtool も同じ理由の差)。
- WS_VISIBLE の作成は WM_PARENTNOTIFY の後に見せる順、見える子の破棄は WM_PARENTNOTIFY の後に隠す順、その後に WM_DESTROY・WM_NCDESTROY。

## 見える進み具合の棒 (guest/wizprog・wizrange・wizbeat・themebar.ja-golden、808、2026-12-22〜25)

- 版 6 の msctls_progress32 を受け継いだ 487x19 の棒。塗りの幅は、棒の幅 × (見せている位置 - 下) / (上 - 下) の最も近い数。
- PBM_SETPOS: 増えれば、見せる位置が 500 ms かけてまっすぐ伸びる (番号 2 のタイマー、33 ms ごと)。光が流れていなければ描き直しを求めず、流れていれば
  求める。伸びの途中でもっと上にすれば、描き直しを求め、前に描いた位置ではなくその時刻の位置から 500 ms かけて伸び直す (guest/wizbeat.ja-golden)。
- 一度も描いていない棒の番号 2 のタイマーは、描き直しを求めるだけ。描いたことがあれば、前に描いてから 150 ms を超えていればその場で描く。減れば直ぐに替わり、同じなら替わらず、どちらも光が流れていなければその場で WM_PAINT を送って最後のエラーを 0 にする。
- 伸び終わりのタイマー: 光が流れていなければその場で描き、流れていれば描き直しを求めるだけ。
- 番号 3 のタイマー (1 秒): いっぱいでなければ光が左の外 (-127) から始まる。光は時刻に関わらず WM_PAINT ごとに 12 画素進み、塗りの右の端を過ぎれば終わる。
- 光が流れる間は、光の上に「塗りを明るくする絵」(部品 7) も塗りの幅に合わせて重なる。濃さ (/ 255) は、光の道のり (127 + 塗りの幅) の進んだ割合の
  511 倍の最も近い数で、255 を超えれば 511 から引く。真ん中で最も濃い。
- 部品 7: 左に 21、右に 20 の縁と間の一列。幅が 41 より狭ければ左右を幅の比で分け、縁の列を真ん中の点で間引く。白い絵で、下の 6 行だけが透けない。
- PBM_SETRANGE・PBM_SETRANGE32: 見えていれば、消去を求めずにその場で描き直して (WM_ERASEBKGND は来ない) 最後のエラーを 0 にする。見えていなければ最後のエラーも変えない。位置が新しい
  範囲より下なら、位置は下の端になり、描き直しは求めるだけで、伸び方は測っていない。
- PBM_SETSTATE: 1〜3 は前の状態、他は 0 を返して替えない。状態が替わるときだけ描き直しを求め (最後のエラーは変えない)、流れている光は消える。塗りの色は
  2 (エラー) が C42B1C、3 (一時停止) が 9D5D00。2 と 3 の間の伸び方と光は測っていない。

## 見出しを描く DrawTextA (guest/drawpanel.ja-golden、808、2026-12-22、体験版 c02c)

VCL のパネルの旗 0x44・0x45・0x46 (DT_VCENTER | DT_EXPANDTABS と、左・中央・右)。3 回とも同じ、終了コード 42。

- 答えは行の数 × tmHeight で、長方形は変えない。描けば最後のエラーは 0。長さ 0 は 0、長さ -1 の空の文字列は 1 を返して何も変えない。
- DT_SINGLELINE が無いので DT_VCENTER は働かず、上端から描く。中央は残りの幅の半分 (負でも小さい方へ丸める) から始める。
- `&` の次の文字の下線は、基線から 1 行空けた 1 行で、文字の進みの幅。

## 送られたメッセージだけの待ちと GetQueueStatus (guest/sendwait.golden、808、2026-12-22、3 回同じ、体験版 47d8)

- MsgWaitForMultipleObjects の待つ種類 QS_SENDMESSAGE (0x40) と、QS_POSTMESSAGE を足した 0x48 は、別のスレッドから送られたメッセージで解ける。投函では
  QS_POSTMESSAGE を含むときだけ解け、待つ種類に無い描き直しとタイマでは解けない。
- GetQueueStatus の上の語は、尋ねた種類のうち今あるもの、下の語は最後に尋ねた後に入ったもの。
- 無いスレッドへの PostThreadMessageA は FALSE で、最後のエラーは 0x5A4。
## 道具のポップアップと有効にせずに見せる SetWindowPos (guest/toolpopup.golden、808、2026-12-21、体験版 b502)

- 隠れた大きさ 0 のポップアップ (様式 0x80000000、拡張 WS_EX_TOOLWINDOW) は枠が無く、作る間に届くのは WM_NCCREATE・WM_NCCALCSIZE・WM_CREATE・WM_SIZE・WM_MOVE。読み返す様式は 0x84000000 (WS_CLIPSIBLINGS が付く)、拡張は 0x80 のまま。
- 大きさ 0 の題名の欄のあるポップアップ (0x84CA0000) を SetWindowPos(NULL, .., NOSIZE | NOMOVE | NOZORDER | NOACTIVATE | SHOWWINDOW = 0x57) で見せると、WM_WINDOWPOSCHANGING (渡した値、旗 0x57)、WM_WINDOWPOSCHANGED (今の長方形、旗 0x10001857)、WM_GETICON (2・0・1) だけが届く。活性にもフォーカスにもならない。TRUE で最後のエラーは 0。
- 見えているウィンドウにもう一度呼ぶと WM_WINDOWPOSCHANGING だけで、最後のエラーは前のまま。
- 見えるポップアップを壊すと WM_UAHDESTROYWINDOW、WM_WINDOWPOSCHANGING (0x97)、WM_WINDOWPOSCHANGED (0x20001897)、WM_DESTROY、WM_NCDESTROY。活性のウィンドウを壊した後の GetActiveWindow は NULL。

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

## 隠れたウィンドウの上の一行の入力欄 (guest/editchild.golden、808 実機、2026-12-22、体験版 4025)

- WS_CLIPCHILDREN の隠れたポップアップへの CreateWindowExA("edit") は、WS_VISIBLE を渡さなければ親へ WM_PARENTNOTIFY だけを送る。
- GetWindowLongA (GWL_WNDPROC) の答える番地は user32.dll の中、SetWindowLongA が最初に返す前の手続きは ntdll.dll の中で、違う値。
  user32 の番地を据え直した後は、どちらも user32 の番地を答える。
- 文字を替えると親へ WM_COMMAND の EN_UPDATE (0x400)、EN_CHANGE (0x300) を送る (同じ文字でも空でも)。空でない文字だけ最後のエラーを 0 にする。
- 始めの EM_GETSEL は 0、EM_GETLIMITTEXT は 30000。WM_SETFONT は 1 を返し、最後のエラーを変えない (CI の Windows Server 2025 では 0 になる。guest/windows-2025/editchild.diff)。
- 手続きを差し替えた入力欄の EnableWindow (FALSE) は、その手続きへ WM_CANCELMODE、WM_ENABLE の順に送る。
- 子を壊す順は、子の WM_UAHDESTROYWINDOW、親の WM_PARENTNOTIFY、子の WM_DESTROY、子の WM_NCDESTROY で、最後のエラーは変わらない。

## 隠れたフォームの RedrawWindow・WM_SETFONT・大きさと位置の変更 (guest/flatsb.golden、808、2026-12-21、体験版 b502)

- 隠れたウィンドウへの RedrawWindow (0x485、RDW_UPDATENOW 付き) は何も送らず TRUE、最後のエラーは変えない。
- DefWindowProcA の WM_SETFONT と WM_GETFONT は 0 (書体を覚えない)。
- 隠れたウィンドウの SetWindowPos (NOZORDER | NOACTIVATE = 0x14) は WM_WINDOWPOSCHANGING (0x14。太い枠なら既定の処理が WM_GETMINMAXINFO) の後、今の長方形と同じなら終わる。位置だけ変われば WM_NCCALCSIZE は無く WM_WINDOWPOSCHANGED (0x81D) と WM_MOVE、大きさだけなら WM_NCCALCSIZE (0x181E)・WM_WINDOWPOSCHANGED (0x101E)・WM_SIZE、両方なら WM_NCCALCSIZE (0x181C)・WM_WINDOWPOSCHANGED (0x1C)・WM_MOVE・WM_SIZE。どれも TRUE で最後のエラーは変えない。
- GetScrollInfo は、スクロールバーの情報の無いウィンドウでは FALSE と ERROR_NO_SCROLLBARS (0x5A7)、受け手には何も書かない。平らなスクロールバーとの関わりは [comctl32.md](comctl32.md)。

## 隠れたメニューつきのポップアップを 800x600 の全画面にする (guest/fullpop.golden・fulldraw.golden、CI の Windows、2026-12-22、体験版 4025)

- 様式から題名の欄を除くと、WM_UAHINITMENU の既定の答えは 1 から 0 になり、旗の並べた印は消える (0xa10 から 0x210)。WM_UAHMEASUREMENUITEM は送らない。
- 隠れたまま SetWindowPos(HWND_TOPMOST、旗 0) で動かすと、WM_WINDOWPOSCHANGED の旗は 8 (SWP_NOZORDER は付かない)、WS_EX_TOPMOST が立ち、終わりの WM_UAHINITMENU は送らない。
- SetMenu(NULL) の枠の変化は WM_MOVE と WM_SIZE を送り、題名の欄が無いのでアイコンは尋ねず、最後のエラーも変えない。
- 題名の欄を除いたウィンドウには WM_DWMNCRENDERINGCHANGED (0) が溜まる。DispatchMessageA はそれを手続きへ渡す前に、枠を変える列 (WM_WINDOWPOSCHANGING 0x37・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED) を送る。
- 見える、枠もメニューも無いウィンドウの DrawMenuBar は WM_WINDOWPOSCHANGED の旗が 0x1837 (SWP_NOREDRAW が付かない) の同じ列だけを送り、TRUE。最後のエラーは変えない。
- 画面 (800x600) からはみ出す 806x606 のウィンドウの GetDC の描ける所と、BeginPaint の rcPaint は画面の中だけ。外の画素の GetPixel は CLR_INVALID。
- 題名の欄のあるウィンドウも枠の無いポップアップも、右・左・上のどちらへはみ出しても同じ (guest/overscr.golden、2026-12-24、体験版 7766・113f)。写した絵の外の部分は、ウィンドウを画面の中へ動かしても出てこない。PrintWindow (PW_CLIENTONLY | PW_RENDERFULLCONTENT) は WM_PAINT を送って描き直させるので、Windows の体験版の記録には画面の外の部分も写る。

## 隠れた子の MoveWindow と、子を見せる ShowWindow の指定 (guest/clipmove.golden、CI の windows-2025、2026-12-22、16 ビットの SkiFree)

- 見える親の隠れた子の MoveWindow: WM_WINDOWPOSCHANGING (旗 0x14、描き直しを求めなければ 0x1C。負の大きさは 0)。同じ長方形ならそれで終わり。大きさが変われば WM_NCCALCSIZE (1)。WM_WINDOWPOSCHANGED の旗は、位置と大きさなら 0x1C、位置だけなら 0x81D、大きさだけなら 0x101E。
- SW_SHOWNORMAL・SW_SHOWNOACTIVATE・SW_SHOWNA・SW_RESTORE・SW_SHOWDEFAULT は、子では SW_SHOW と同じ列で 0。見えていれば何も送らず 0x18。
- 親が WS_CLIPCHILDREN なら、子の WM_NCPAINT と WM_ERASEBKGND は ShowWindow の中で届く。無ければ (guest/childshow.golden) 子の最初の WM_PAINT の処理まで待つ。親がそれ自身も子なら (guest/sfxpress.golden の view)、親へは WM_ERASEBKGND も届かない。

## 隠れた枠つきのウィンドウの枠を変える SetWindowPos (guest/swpnoz.golden、808、2026-12-21、体験版 e155)

- 0x37 (SWP_NOSIZE・SWP_NOMOVE・SWP_NOZORDER・SWP_NOACTIVATE・SWP_FRAMECHANGED) は、HWND_TOPMOST・HWND_NOTOPMOST・HWND_BOTTOM・HWND_TOP のどれでも同じ列 (WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED) を送り、WINDOWPOS の後ろの窓は渡した値のまま。重ね順も WS_EX_TOPMOST も変えず、最後のエラーも変えない。

## 題名の欄のアイコンを尋ねる一度 (guest/dragaccept.golden、808、2026-12-20)

- 題名の欄のあるメニューの無いウィンドウへの WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) はウィンドウごとに一度だけ。枠の変化 (DrawMenuBar・SetMenu・SWP_FRAMECHANGED)、DefWindowProcA(WM_NCACTIVATE)、DefWindowProcA(WM_STYLECHANGED) のうち最初のものが送り、後のものは送らない (WM_NCACTIVATE の後の DrawMenuBar、DragAcceptFiles の後の WM_NCACTIVATE・DrawMenuBar は WM_GETICON を送らない)。
- 最後のエラーを 0 にするのはプロセスで最初の一度だけで、どの呼び出しが尋ねたかによらない (最初のウィンドウの WM_STYLECHANGED が 0 にした後は、別のウィンドウの最初の DrawMenuBar も 1234 のまま)。
- DefWindowProcA(WM_STYLECHANGED) は様式が変わらなければ何も送らない。拡張様式が変わった、まだ尋ねていない隠れたウィンドウで WM_GETICON を送る。

## ウィンドウを壊す間の手続きが、ウィンドウを壊す・作る・並べ替える (guest/destroynest.golden、CI の Windows、2026-12-25、2 回同じ)

- WM_DESTROY は親が先に、WM_NCDESTROY は子が先に届く。送っている間もウィンドウは普通に在り、手続きは何でもできる。
- 次に WM_DESTROY を送る兄弟は、今のウィンドウへ送る前に決まる。そのため、手続きが自分を一番下へ下げると、WM_DESTROY が二度届く (`t/ad/lower a`)。
  決まっていた兄弟を手続きが壊すと、その後ろの兄弟には WM_DESTROY が届かず、WM_NCDESTROY だけが届く (`t/ad/destroy b` の e)。
- 壊しかけのウィンドウを DestroyWindow でもう一度壊すと、WM_UAHDESTROYWINDOW から全てを送り直して TRUE。WM_NCDESTROY の中でも同じなので、
  WM_NCDESTROY が二度届くことがある (`t/tz/destroy t`)。外側の DestroyWindow は、壊れたウィンドウへはもう何も送らずに TRUE を返す。
- WM_NCDESTROY を送る前に、ウィンドウは親の子の並びから外れる。外れたウィンドウを親にした CreateWindowEx は、新しいウィンドウへ WM_NCDESTROY だけを
  送り、WM_NCCREATE を送らずに ERROR_INVALID_PARAMETER で NULL を返す (`t/tz/create t`)。外れる前なら、WM_DESTROY の中でも子を作れる。
- WM_DESTROY を送り始めた DestroyWindow のウィンドウと、外れたウィンドウの SetWindowPos は、ERROR_INVALID_PARAMETER で FALSE。

## ウィンドウのプロパティ (guest/propwide.golden)

- SetProp・GetProp・RemoveProp の A 版と W 版は名前の表 (グローバルのアトム) を共にする。大文字と小文字を区別しない。
- 無いウィンドウは 0x578 (EnumProps* の答えは -1)。名前の NULL は Set なら 0x57、Get と Remove なら最後のエラーを変えずに 0。空の名前は 0x7B、
  256 文字以上と "#0" は 0x57、表に無い名前の Get は 2。"#4660" は番号 4660。
- 番号は 0xC000 以上の、表に無いものでも受ける。そのプロパティの列挙は呼び返しを呼ばず、最後のエラーを 6 にする。
- 名前で付けると参照の数を一つ足す (番号で付けても足さない)。外すと、名前で指したか名前で付けたプロパティなら一つ減らす。名前で付けて番号で
  外しても、番号で付けて名前で外しても一つ減る。
- 外した所には並びの最後のプロパティが入る。列挙は始めの並びを順に渡し、呼び返しが外したものも名前が残っていれば渡す。呼び返しが 0 なら止まり、
  答えは最後の呼び返しの答え (一度も呼ばなければ -1)。A 版の名前はコードページのバイトで、無い字は `?`。

## ダイアログの項目の数とチェック (guest/dlgitem.golden)

- GetDlgItemInt は大きさ 94 の WM_GETTEXT を送る。子があれば最後のエラーを 0 にする。先の空白 (タブは読まない) を飛ばし、符号付きなら '-' の
  一つごとに符号を反転する ('+' は読まない)。数字でない字で止まると、そこまでの値を返して印は偽。範囲を超えれば 0。符号付きの -2147483648 だけは
  値 0x80000000 で印は偽。
- SetDlgItemInt は WM_SETTEXT を送る。符号付きの -2147483648 は "-0" になる。
- CheckRadioButton は番号が範囲の子へ、番号の順でなく子を作った順に BM_SETCHECK を送る。範囲が逆でも当てはまる子が無くても TRUE。
- 文字の Static は BM_SETCHECK・BM_GETCHECK に 0 を返す。

## まとめて窓を動かす (guest/defer.golden)

- DeferWindowPos は、数の見込みを超えて覚えても同じハンドルを返す。
- EndDeferWindowPos は、覚えた順にウィンドウごとの WM_WINDOWPOSCHANGING と WM_NCCALCSIZE を送る (この間はどのウィンドウも動かない)。全てのウィンドウを置いた後で、覚えた順に WM_WINDOWPOSCHANGED を送る。
- 同じウィンドウを二度覚えると二度置く。一度目の WM_WINDOWPOSCHANGED の WINDOWPOS は一度目の置き場所で、GetWindowRect はもう最後の置き場所。
- 親の違うウィンドウを覚えた束は、何も送らずに TRUE で、最後のエラーは ERROR_HWNDS_HAVE_DIFF_PARENT (1441)。
- 無い束は ERROR_INVALID_DWP_HANDLE (1405)。無いウィンドウの DeferWindowPos は NULL (1400) で、束は残る。
- 負の数の BeginDeferWindowPos は ERROR_INVALID_PARAMETER (87)。

## MessageBoxA (guest/msgbox.golden、CI の Windows Server 2025)

- 箱と子の様式・寸法・並び、キー操作、持ち主が受けるメッセージは golden の通り。持ち主には IMN_CLOSESTATUSWINDOW が届かず、閉じた後の WM_NCACTIVATE の wParam は 0。
- 子の書体は Segoe UI の高さ -11。tmHeight 13・tmAscent 11 は VDMX の値 (usWin の値からは 15・12)。
- 本文の行を分けた空白の幅は、その行の幅に数える。
- 字の画素は実機と一致しない: Segoe UI の字の命令を sake は実行できないので、命令を使わない輪郭で描く (送り幅は hdmx の値で実機と同じ)。

## ウィンドウのフック (guest/hookown.golden、CI の Windows、2026-12-26)

- `SetWindowsHookExA`: 関数が NULL は 1427、-1 から 14 の外の種類は 1426、モジュール無しで全てのスレッドは 1428、無いスレッドの番号は 87。成功は最後のエラーを変えない。
- `UnhookWindowsHookEx`: NULL・でたらめな値・外した後のハンドルは 1404。
- `CallNextHookEx`: フックの外で呼ぶと 0 で、最後のエラーは変えない。
- 後に掛けたフックから呼ぶ。`CallNextHookEx` を呼ばなければ、前に掛けたフックは呼ばれない。
- `WH_GETMESSAGE`: `PM_NOREMOVE` で見るメッセージでも呼び、code は 0、wParam は取り除くなら 1。スレッドへ投函したメッセージ (hwnd が NULL) でも呼ぶ。関数の書き換えた MSG が取り出しの答えになる。

## コンボボックスの外の、縁の無い一行の Edit (guest/editline.golden、CI の Windows)

- 描くときは WM_CTLCOLOREDIT を二度送る。一度目の DC はシステムのフォント、二度目は WM_SETFONT のフォント。描く前に HideCaret を呼ぶので、
  キャレットを持たなければ最後のエラーが ERROR_ACCESS_DENIED になる。
- 左の余白は、文字集合が SHIFTJIS_CHARSET のフォントでは大きさによらず 1、右は 0。WM_SETFONT の無いシステムのフォントは 0。
- WM_CHAR は、文字が変われば EN_UPDATE、描き直し、EN_CHANGE の順に送って 1 を返す。先頭の Backspace は何も送らない。
- VK_HOME と VK_END はいつも描き直し、VK_LEFT と VK_RIGHT はキャレットが動くときだけ描き直す。
- クリックのキャレットは、押した位置に最も近い文字の境目 (ちょうど中ほどなら後ろ)。
- WM_GETDLGCODE は、どのメッセージを渡しても 0x89 (DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS)。
- 選択は、フォーカスのある間だけ反転して見せる。選択を残してフォーカスを失うと、後で描き直す。

## 活性を替えない ShowWindow の表示と非表示 (guest/showhide.golden、CI の Windows、2026-12-26)

アプリが前面で、活性でないメニューの無い最上位のウィンドウ (ポップアップ・重なるウィンドウ・持ち主のあるポップアップ) に当てた。

- SW_SHOWNOACTIVATE は重なりの順を変えない。WM_WINDOWPOSCHANGING の旗は 0x57、WM_WINDOWPOSCHANGED は 0x10001857。見えるウィンドウには何も送らない。
- SW_HIDE は重なりの順を変えない。旗は 0x97 と 0x20001897 (持ち主のあるウィンドウは 0x1897)。持たれるウィンドウは隠れない。
- SW_SHOWNA は持ち主の組ごと先頭へ動かし、活性のウィンドウも越える。順が変われば組の全てが WM_WINDOWPOSCHANGED を受け、
  変わらなければ隠れていたウィンドウだけが SWP_NOZORDER 付きで受ける。見えるウィンドウへは WM_SHOWWINDOW と WM_WINDOWPOSCHANGING を
  送り、順が変われば組の全ての WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED が続く。
- どれも最後のエラーを変えない。

## 活性を替える ShowWindow の表示と非表示 (guest/showactive.golden、CI の Windows、2026-12-26)

- 同じスレッドの別のウィンドウが活性のときに隠れたウィンドウへ SW_SHOW すると、持ち主の組ごと先頭へ動かして活性にする。活性にする段の
  2 回目の WM_WINDOWPOSCHANGING は組の全てへ送る。最後のエラーは 0。
- 活性のウィンドウへの SW_HIDE は、隠してから、順で隠すウィンドウの次 (後ろが尽きれば前から) の持ち主の無い見えるウィンドウを
  組ごと先頭へ動かして活性にする。隠すウィンドウの組が先頭になければ、先に先頭へ動かす。
- 同じスレッドの中でフォーカスが移るときは、入力文脈が同じなので WM_IME_NOTIFY は来ない。

## 見えるウィンドウの重なりの順と活性とフォーカス (guest/activate.golden、実装は sake-user32-core の fronting と sake-user32 の input/front)

- 持ち主の組ごと動き、順が変われば組の全てを描き直して WM_WINDOWPOSCHANGED (0x1813、活性にするウィンドウは 0x1803) を送る。一番下へ動かしたウィンドウも描き直す。
- 後ろの窓は新しい順のすぐ前。先頭と、既定の IME のウィンドウがすぐ上にいるウィンドウはゲストの窓でない。一番下へ動かした組の先頭は HWND_BOTTOM。
- 活性にする呼び出しは HWND_BOTTOM や「ウィンドウの後ろ」でも組を先頭へ動かす。順が変わらず、IME のウィンドウが組の中にいれば、活性にするウィンドウだけを描き直す。IME のウィンドウが組の上にいれば何も描かない。
- SetActiveWindow と SetFocus は、WM_NCACTIVATE(0)・WM_ACTIVATE(0)、WM_WINDOWPOSCHANGING、描き直し、WM_WINDOWPOSCHANGED、WM_NCACTIVATE(1)・WM_ACTIVATE(1)、フォーカスの順。
- SetWindowPos (SWP_NOACTIVATE なし) と BringWindowToTop は、WM_WINDOWPOSCHANGING の後で前の活性を外し、もう一度 WM_WINDOWPOSCHANGING を送る。
- 活性でないウィンドウへの SetFocus は、活性にした後でもう一度そのウィンドウ自身からフォーカスを移す (IME の状態の窓の開閉は知らせない)。
- 活性のウィンドウへの SetActiveWindow とフォーカスのあるウィンドウへの SetFocus は何もせず、最後のエラーを替えない。

## メニューの追跡 (crates/sake-user32-core/src/track/record.txt、CI の Windows、2026-12-26)

- 持ち主が受けるメッセージの順と値は記録の通りで、決まりは `sake_user32_core::track` にある (試験が記録の全ての場面を同じ操作で動かして比べる)。
- TrackPopupMenu は TPM_RETURNCMD が無ければ、選んでも Escape で取り消しても 1 を返す。TPM_NONOTIFY は WM_ENTERMENULOOP・WM_INITMENU・WM_INITMENUPOPUP・WM_UNINITMENUPOPUP・WM_EXITMENULOOP を送らず、WM_MENUSELECT と WM_CAPTURECHANGED は送る。
- TPM_RIGHTALIGN | TPM_BOTTOMALIGN のメニューは、画面の左の端をはみ出すと端に寄せる。
- sake の TrackPopupMenu (`sake-user32` の `menu::tracking`、guest/menupopup.golden) は、ポップアップの絵をまだ描かないので、`sake agent` と `sake run --undrawn-menus` でだけ開く (他の実行は扱わない機能として止まる)。メニューの外のクリック、サブメニューの項目をマウスで指すこと、左でないボタン、大きさを測っていない項目も扱わないものとして止まる。
- 開いたメニューの文字の他の画素 (CI の Windows、`sake-user32-core` の `popup/draw.record`): 下地は F9F9F9、ウィンドウの端の 1 画素が E5E5E5。区切りは項目の上から 4 の行の、左右の端から 9 までの D7D7D7。選んだ項目は左右の端から 6 の所の、角の丸い黒の 1 画素の囲み (灰色の項目も)。チェックとサブメニューの矢印は灰色の固定の画素。`popup::paint` がこの画素の長方形の列を答える。sake の追跡はまだウィンドウに描かない (文字の画素が揃ってから)。

## 子のウィンドウの SetParent (guest/reparent.golden、実装は sake-user32 の reparent)

- 見える子は先に隠し (WM_SHOWWINDOW(0)、後ろの窓 0 の WM_WINDOWPOSCHANGING 0x97、前の親の WM_ERASEBKGND、WM_WINDOWPOSCHANGED 0x1897)、付け替えた後で見せ直す (0x57・0x1857)。
- 付け替えは WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOZORDER、親のクライアントからの位置)、WM_CHILDACTIVATE、親が替わるときだけ WM_WINDOWPOSCHANGED (0x80d) と WM_MOVE。
- 子は次の親の子の並びの先頭に入り、親のクライアントからの位置を保つ。返り値は前の親で、最後のエラーは変えない。
- 自分自身か子孫を親にすると NULL で ERROR_INVALID_PARAMETER。

## モーダルのダイアログの置き場と、見える持ち主との順 (guest/dlgplace.golden・dlgfront.golden、CI の Windows)

- DS_CENTER の無いダイアログの角は、持ち主のクライアント領域の左上 (持ち主が無いか DS_ABSALIGN なら画面の原点) からテンプレートの x・y を足した所。x は (x × 基本の幅 + 2) / 4、y は (y × 基本の高さ + 4) / 8 (どちらも切り捨て)。作業の領域に収め、下は 4 画素を残す。
- 見える持ち主は、止める前にフォーカスを失う (WM_CANCELMODE → WM_KILLFOCUS → WM_IME_SETCONTEXT → WM_ENABLE 0)。
- 活性になったダイアログは、覚えた子へフォーカスを移し、自分には WM_SETFOCUS を受けない。
- 持ち主が見える場合は WM_DWMNCRENDERINGCHANGED (1) を見せる前に受け、輪に入って待つ前に持ち主へ WM_ENTERIDLE を送る。
- EndDialog は、隠した後でダイアログを非活性にして持ち主を活性にする。持ち主の WM_NCACTIVATE の wParam は 1。隠した WM_WINDOWPOSCHANGED の旗は 0x1897。
- 活性が持ち主の持つ別のポップアップのときも、ダイアログはそのポップアップから活性を受け取り (lParam はポップアップ)、ポップアップのフォーカスは持ち主を止めるときには外れない。EndDialog は持ち主を活性にし、重なりはダイアログ、ポップアップ、持ち主の順に並べ直してポップアップを持ち主の上に残す (guest/dlgsibling.golden)。

## 既定の押しボタンの無いダイアログ (guest/dlgnodef.golden、CI の Windows)

- DM_GETDEFID は IDOK (1) と DC_HASDEFID を返す。DM_SETDEFID で番号を 0 にした後は 0。
- 見せる前の DM_GETDEFID は、既定の番号を決めたダイアログ (BS_DEFPUSHBUTTON の子があるか DM_SETDEFID した) にだけ送る。

## ホットキー (guest/smallwin.golden、決まりは sake-user32-core の hotkey)

- 同じ (ウィンドウ、番号) に別のキーの組は重ねて登録できる。同じキーの組は別の番号でも ERROR_HOTKEY_ALREADY_REGISTERED (1409)。
- 無い番号の UnregisterHotKey は ERROR_HOTKEY_NOT_REGISTERED (1419)。成功する呼び出しは最後のエラーを変えない。
- 修飾が丁度合う押下だけが WM_HOTKEY になる (lParam は下の語が MOD_*、上の語が仮想キー)。そのキーの押下はウィンドウへ送らず、
  離しは送るが「前は押していた」の印が無い。修飾キーの押下と離しは普通に送る。
- スレッドのホットキーの WM_HOTKEY は hwnd が NULL。

## W のクラスの API と SendNotifyMessage が断る番号 (guest/wideclass.golden、CI の Windows、2026-12-26)

- RegisterClassW は同じ名前の二度目が ERROR_CLASS_ALREADY_EXISTS (1410)。GetClassInfoW の答えの名前は照会した番地で、小アイコンとメニューは無い。
- SendNotifyMessageA・W は同じスレッドのウィンドウでも、0x400 未満のポインタを渡すメッセージを手続きへ渡さずに FALSE にする。
  最後のエラーは番号ごとに違う (ERROR_MESSAGE_SYNC_ONLY、87、487、5、1400、または変えない)。A と W で同じ。
  番号の表は `sake_user32_core::notify` (試験が記録の 1024 番号の全てと照らす)。
- PostMessage が断る番号の集まり (guest/postsys.golden) とは違う。
- メニューの行 (guest/menubar.golden): 行の項目の当たりは HTMENU で、押すと (二度押しの WM_NCLBUTTONDBLCLK でも) DefWindowProc が SC_MOUSEMENU (0xF095) を送る。行だけを選んでいる間の WM_ENTERIDLE の lParam は 0。開いたポップアップは項目の下に左をそろえて置き、GetMenuItemRect はウィンドウを指さなければ開いているポップアップの項目を答える。sake は TrackPopupMenu と同じく絵を描かない実行でだけ開き、システムメニューへの移動、サブメニューの項目をマウスで指すこと、メニューの外のクリックは扱わない機能として止まる。
- Alt だけを押して離すと (guest/menubar.golden)、WM_SYSKEYDOWN (lParam 0x20000001) と WM_SYSKEYUP (0xC0000001) が届き、TranslateMessage はどちらにも TRUE を返して文字を積まない。DefWindowProc が両方を受けると SC_KEYMENU (0xF100、lParam 0) を送り、行の初めの項目を選んだ状態で追跡が始まる。WM_SYSKEYDOWN を DefWindowProc に渡さなければ送らない。sake は Alt と他のキー・ボタンの組、F10、メニューの行の無いウィンドウは扱わない機能として止まる。

## SendMessageTimeout と SetProcessDPIAware (guest/sendtimeout.golden、CI の Windows、2026-12-26)

- 同じスレッドのウィンドウへの SendMessageTimeoutA・W は、旗と期限によらず手続きをその場で呼び、答えを lpdwResult へ書いて TRUE。手続きの置いた最後のエラーは残る。
- 壊したウィンドウへは lpdwResult に 0 を書き、ERROR_INVALID_WINDOW_HANDLE で FALSE。
- SetProcessDPIAware の後は IsProcessDPIAware が TRUE。どちらも最後のエラーを変えない。

## 書体の無いダイアログのテンプレート (guest/dlgnofont.golden、CI の Windows)

- DS_SETFONT の無いテンプレートは系の書体の基準の単位 (横 8・縦 16) で置き、WM_SETFONT を送らず、ダイアログと子の WM_GETFONT は 0。
- WS_POPUP と WS_DLGFRAME だけのテンプレートの窓は、拡張の様式に WS_EX_WINDOWEDGE と WS_EX_CONTROLPARENT が付く。

## W 版の項目の文字と字の種類 (guest/dlgtextw)

- W 版のダイアログの中のコントロールは UTF-16 で文字を読み書きする。WM_GETTEXT の切り詰めは単位の数で、サロゲートの組の間でも切る。
- SetDlgItemTextW は最後のエラーを変えない (SetDlgItemTextA は 0 にする)。無い番号は ERROR_CONTROL_ID_NOT_FOUND。
- IsCharAlphaNumericW・IsCharUpperW・IsCharLowerW は CT_CTYPE1 の印の答え (仮名は英字でない)。全単位で一致。

## 起動直後の隠れた持ち主のモーダルと、矩形の固定文 (guest/dlgsplash.golden・dlgrects.golden、CI の Windows)

- 活性のウィンドウが無く持ち主が隠れていると、ダイアログは隠れたまま活性になってから見せる。テストのプロセスは他のアプリが前面のままで、WM_NCACTIVATE は 0。
- 題名の欄の無い枠だけのダイアログは WM_DWMNCRENDERINGCHANGED を受けない。
- SS_BLACKRECT・SS_GRAYRECT・SS_WHITERECT・SS_BLACKFRAME・SS_WHITEFRAME の子は、様式をそのまま持ち WM_GETDLGCODE は DLGC_STATIC。

## 幅に入らない固定文の折り返し (guest/ctlwrap.golden、CI の Windows)

- SS_LEFT・SS_CENTER・SS_RIGHT の STATIC は、文字が幅に入らなければ DrawText の DT_WORDBREAK の行に分けて、上から tmHeight ずつ下げて書く。コントロールの高さより下の行は切り取る。
- 右寄せと中央の行の幅は、折り返した所の空白を一つだけ除いて数える。続く空白の残りは幅に入る。
- フォントを選ばないコントロール (既定の SYSTEM_FONT) も同じに折り返し、tmHeight は 16 (1252)。
- 字の画素は MS Gothic と SYSTEM_FONT と "MS Shell Dlg" (Microsoft Sans Serif、高さ -11、docs/measured/gdi32.md) で照合した。

## 矩形と枠の固定文 (guest/ctlframe.golden、CI の Windows)

- SS_BLACKRECT・SS_GRAYRECT・SS_WHITERECT は全面を、SS_BLACKFRAME・SS_GRAYFRAME・SS_WHITEFRAME は外の 1 画素を塗る。色は黒が COLOR_3DDKSHADOW、灰が COLOR_3DSHADOW、白が白。枠の内側は親の絵のまま。
- 親はコントロールごとに WM_CTLCOLORSTATIC を一度受ける。

## メニューの行の項目の MF_GRAYED と MF_DISABLED の片方だけ (guest/menugray)

- WM_UAHDRAWMENUITEM の状態の語は、MF_GRAYED だけなら MF_GRAYED と MF_DISABLED の両方と同じ (ODS_GRAYED と ODS_DISABLED)、MF_DISABLED だけなら ODS_DISABLED だけ。
- 項目の長方形の画素は、三つの状態がどれも同じで、状態の無い項目と違う (CI の Windows で GetWindowDC から読んだ)。

## SetFocus(NULL) (guest/nullfocus)

- フォーカスがあれば最後のエラーを 0 にして、そのウィンドウへ WM_KILLFOCUS (wParam 0) と WM_IME_SETCONTEXT (0) を送り、前のフォーカスを返す。活性のウィンドウは変わらない。
- フォーカスが無ければ 0 を返すだけで、最後のエラーは変えない。
- フォーカスの無いところから SetFocus で当てるときは、最後のエラーを 0 にしてから WM_IME_SETCONTEXT と WM_SETFOCUS を送る。

## 隠れた活性のウィンドウの SW_MAXIMIZE (guest/showmax)

- 順は WM_GETMINMAXINFO、(最後のエラーを 0 に)、WM_WINDOWPOSCHANGING (旗 0x8060、画面の大きさに縁を足した長方形)、WM_NCCALCSIZE (旗 0x9864、作業の領域に縁を足した長方形)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (旗 0x10008064)、WM_UAHINITMENU。WM_SHOWWINDOW と活性化は送らない。
- 様式に WS_VISIBLE と WS_MAXIMIZE が立ち、WM_SIZE の wParam は SIZE_MAXIMIZED。戻り値は 0、最後のエラーは 0。
- CI の Windows は画面 1024x768、作業の領域の下端 720。SM_CXMAXIMIZED・SM_CYMAXIMIZED は 1040・736。

## WS_VISIBLE で作る持ち主つきのポップアップ (guest/showpopup)

- 測った形は、活性の持ち主の上に作る、WS_POPUP・WS_BORDER・WS_CLIPCHILDREN で幅 0 のもの。作る列 (WM_NCCREATE から WM_MOVE まで) の後、ポップアップへ WM_SHOWWINDOW と WM_WINDOWPOSCHANGING (旗 0x43)、(最後のエラーを 0 に)、持ち主へ WM_WINDOWPOSCHANGING (0x13)・WM_NCACTIVATE (0)・WM_ACTIVATE、ポップアップ (0x3) と持ち主 (0x13) へもう一度 WM_WINDOWPOSCHANGING、ポップアップへ WM_NCACTIVATE (1)・WM_ACTIVATE (フォーカスが移る)・WM_WINDOWPOSCHANGED (0x10001847)。幅が無いので WM_NCPAINT と WM_ERASEBKGND は送らない。
- 中に作る WS_VISIBLE のボタンは、ポップアップが子を切り抜く様式でも作れる。クライアントに面積が無いので親も子も描き直さず、ポップアップへ WM_PARENTNOTIFY が届くだけ。

## 16 ビットの窓の値と手続きの差し替え (Castle of the Winds)

- 16 ビットの Get/SetWindowLong と Get/SetWindowWord の番号は Windows 3.1 の windows.h の値。16 ビットだけの振る舞いは実機未確認。
- GWL_WNDPROC の値は far の番地。プログラムの手続きはその番地、システムのコントロールの手続きはゲートのセグメントの中の入口になり、CallWindowProc でも直の呼び出しでも呼べる。
- 投函するメッセージのうち、引数の先の写しが要るものは拒む。

## 親が既定でないブラシを答える押しボタン (guest/ctlbrush)

- WM_CTLCOLORBTN の答えが LTGRAY_BRUSH でも、DC の文字と背景の色を替えても、押しボタンの画素は既定のブラシのときと同じ (面は COLOR_3DFACE、文字は黒)。

## 見えるポップアップの最大化 (guest/showpopmax)

- 持ち主のある枠の無いポップアップへの SW_SHOWMAXIMIZED は、作業の領域でなく画面の全体に縁を足した長方形にする。
- メッセージは WM_GETMINMAXINFO、WM_WINDOWPOSCHANGING (0x8020)、WM_NCCALCSIZE、持ち主の WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (0x8024)。WM_SHOWWINDOW と活性化は送らない。

## 見える押しボタンの移動 (guest/movebutton)

- 大きさを変えない MoveWindow は、親を消してから親を描き直す。前の長方形が親のクライアントの外だったボタンは自分も描き直し、中にあったボタンは画素を移すだけで WM_PAINT を受けない。

## SysListView32 のマウスのボタン (guest/listclick.golden、CI の Windows、2026-12-27)

隠れたレポート表示の一覧へ、ボタンを離すメッセージを先に積んでから押すメッセージを送って測った。

- どのボタンを押しても、初めに SetCapture と ReleaseCapture をして (WM_CAPTURECHANGED)、NM_RELEASEDCAPTURE を知らせる。ボタンを待つときはもう一度捕まえ、離れたら WM_CAPTURECHANGED を受けてから残りを行う。離れたメッセージは手続きに配らない。
- 項目の文字の外 (列の 2 列目や列の右、項目の下) は、項目の無い所。知らせの iItem は -1 で、iSubItem は列の合計の右なら -1、他は 0。
- 選んでいない項目を修飾キー無しで押すと、押した時にキーの移動と同じ手順で選ぶ。選んでいる項目は、押した時にフォーカスと選びを立て、左なら離してから他の選びを外す。
- Ctrl は離してから選びを入れ替える。Shift は起点からの範囲を押した時に選び、Ctrl の無い Shift は範囲の外の選びを外す。起点は plain・Ctrl・右で押した項目になり、Shift・何も無い所・ダブルクリックでは変わらない。
- 何も無い所は、離してからフォーカスの項目の選びを外して全ての選びを外し、Ctrl なら何もしない。一つしか選べない一覧は修飾キーに依らず押した時に行う。
- フォーカスの無い一覧は、項目を押せば離した後で SetFocus し、何も無い所の左は待つ前に SetFocus して NM_CLICK を知らせない。
- 左は NM_CLICK、右は NM_RCLICK の後、親が 0 を返せば一覧へ画面の座標の WM_CONTEXTMENU を送る (DefWindowProc が親へ渡す)。ダブルクリックは NM_DBLCLK と (項目なら) LVN_ITEMACTIVATE、右は NM_RDBLCLK だけで、項目もフォーカスも変えず、ボタンも待たない。
- フォーカスを手放すのを親が拒むと、離した後で元のフォーカスの項目の選びを外す。

- フォーカスのある押しボタンを動かすと、MoveWindow は最後のエラーを 0 にする。描き直しはフォーカスの無いボタンと同じ。

## SysListView32 のドラッグの始まり (guest/listdrag.golden、CI の Windows、2026-12-27)

隠れたレポート表示の一覧へ、移動・キー・他のボタン・ボタンを離すメッセージを先に積んでから、押すメッセージを送って測った。

- ボタンを待つ間の移動が、押した点の横と縦の [-4, 4) の中なら配らずに待ち続ける。外ならドラッグになる。
- 項目の文字を押したドラッグは、捕まえを放し (WM_CAPTURECHANGED)、その項目にフォーカスと選びを立てる組をもう一度尋ね
  (LVN_ITEMCHANGING)、LVN_BEGINDRAG (右は LVN_BEGINRDRAG) を知らせる。ptAction は押した点。親が尋ねを拒んでも知らせる。
  NM_CLICK は知らせず、フォーカスは取らず、ボタンを離すメッセージは列に残る。離した後に行うはずの、他の選びを外す手順は行わない。
- Ctrl (Shift 無し) で押した項目のドラッグは、選びを入れ替えず、元のフォーカスを外してからその項目にフォーカスと選びを立て、
  尋ね直さずに知らせる。
- ダブルクリックは待たないので、ドラッグにならない。
- 左か右のボタンの離れのほか、押したのと違うボタンを押すメッセージと WM_CANCELMODE でも、待ちはクリックとして終わる。
  キーは配られる (LVN_KEYDOWN、WM_CHAR は列に残る)。Esc もドラッグの待ちを止めない。
- 一つしか選べないフォーカスの無い一覧の、文字の無い所の左は、ボタンを待たずにフォーカスを取り、知らせない。
- 文字の無い所を押して境を越えると、選べる一覧では範囲の囲み (LVN_MARQUEEBEGIN) になる。
- PostMessageA と PostThreadMessageA で積んだ WM_MOUSEFIRST から WM_MOUSELAST までのメッセージの MSG の pt は、lParam の点
  (下の 2 バイトが横、上の 2 バイトが縦、符号付き)。他のメッセージはカーソルの位置。

## SysTabControl32 のマウスのボタンとキー (guest/tabclick.golden、CI の Windows、2026-12-27)

- 左のボタンを押すと、選んでいない見出しは TCN_SELCHANGING → (TRUE なら何もしない) → 選びを替える → TCN_SELCHANGE。フォーカスは取らない。
  選んでいる見出しは SetFocus。TCS_FOCUSONBUTTONDOWN は選んでいない見出しでも先に SetFocus、TCS_FOCUSNEVER は取らない。
- 左のボタンが離れると、押した所と関わりなく NM_CLICK。右が離れると NM_RCLICK で、0 が返れば WM_CONTEXTMENU。
  右と中の押下、ダブルクリックは何もしない。
- WM_KEYDOWN は TCN_KEYDOWN (flags は lParam の上の語、答えは見ない) の後、左右は隣、Home と End は端を選ぶ
  (上下・Page・空白・文字は何もしない)。選びが無いときの左右は最初の見出し。
- 見えるタブは、選びを替えると TCN_SELCHANGE の前に WM_PAINT が届く。まだ一度も描いていなければ二度。
- フォーカスのある選んだ見出しには、見出しの長方形を 1 画素縮めた DrawFocusRect の点線。
- WM_NCHITTEST は見出しの上が HTCLIENT、他は HTTRANSPARENT (本体の中も)。
- TCM_SETCURSEL(-1) は前の選びを返して選びを無くす。

## 縁と横のスクロールバーのある子 (guest/childframe)

- WS_BORDER の子の枠は四辺に 1 画素で、色は COLOR_WINDOWFRAME。80x64 の子に WS_HSCROLL を足すと、クライアントは 78x45 (縁の内側の下 17 行がバー)。
- バーの地は 0xF0 の灰色で、一番上の行だけは COLOR_WINDOW。範囲 0 から 100 のつまみは 17 列で、左の矢印の右から始まり、バーの 9 行目と 10 行目に描く。矢印の三角は出ない。
- 隠れた子への SetScrollRange が様式を変えないとき、無いバーへの範囲 0 から 0 は最後のエラーを 0 にし、あるバーへの範囲は最後のエラーを変えない。
- WS_BORDER だけの子は縁だけを描く。WS_VSCROLL だけの子は左端の 1 列が COLOR_WINDOW の縦のバーで、位置が最大 (ページ 0) のつまみは下の矢印の上に着く。
- 隠れた子への SetScrollPos は位置を置くだけで、題名の欄を描き直さない。

- 持つポップアップが活性のときの持ち主やその子への SetFocus は、ポップアップを非活性にして持ち主を活性にする。持ち主がフォーカスの相手なら、活性の移りで当たった後で同じウィンドウから移し直す (guest/setfocusowner.golden)。

- 見えない WS_CLIPCHILDREN の子の中に、WS_VISIBLE のボタンを作れる。親を見せると親の枠と背景の後でボタンが描かれる (guest/hiddenbar.golden)。
- BS_OWNERDRAW のボタンは、WM_PAINT・押した形とフォーカスの変化・使えるかの変化で、親へ WM_CTLCOLORBTN と WM_DRAWITEM を同じ DC で送る。BM_SETSTATE は ODA_SELECT、フォーカスの出入りは ODA_FOCUS、他は ODA_DRAWENTIRE (guest/ownerbutton.golden)。

## ダイアログの、ゲストのクラスの部品 (guest/dlgownclass.golden、CI の Windows)

- 項目のクラスがダイアログのモジュールに登録したゲストのクラスなら、項目の順に CreateWindowExA と同じメッセージ (WM_NCCREATE から WM_SHOWWINDOW まで) を手続きへ送って作る。様式に WS_CHILD を足し、拡張の様式に WS_EX_NOPARENTNOTIFY を足す。
- 作り終えるごとに、テンプレートの書体があればダイアログの書体の WM_SETFONT (描き直さない) と WM_GETDLGCODE (0、0) を送り、次の項目へ進む。

## SysListView32 の文字で項目を探す入力 (guest/listtype.golden、CI の Windows)

- フォーカスの無い一覧は、文字で何もしない。
- 打った字のたびに親へ LVN_INCREMENTALSEARCH (W の親は W の番号) を送る。iStart は 0、flags は 0x26、lParam は -1、pt と vkDirection は 0、psz は打った字の並び。
- 親が lParam を -1 のままにすれば一覧が探す。項目の番号を書けばその項目を選び、他の値なら何も選ばない。打った字は残る。
- 打った字が全て同じ (大文字と小文字を区別) なら、その 1 字をフォーカスの次の項目から探す。そうでなければ打った字の並びをフォーカスの項目から探す。どちらも先頭へ回り、大文字と小文字を区別せずに先頭を比べる。
- 見つけた項目へは、修飾キーの無い移るキーと同じ知らせで移る。
- 前の字のメッセージの時刻から 900 ミリ秒の字は続き、1100 ミリ秒の字は新しい並びになる (GetDoubleClickTime は 500)。
- 打った字は、移るキー (VK_PRIOR から VK_DOWN) を動かすとき、WM_KILLFOCUS、Ctrl を押した字、0x20 より小さい字で消える。0x7F は字として足す。
- 打った字の無いときの空白は、探さずに空白の動きをする。
- 親が LVN_KEYDOWN に 0 でない値を返すか、Ctrl と空白を押すと、次の WM_CHAR を一つ受け流して TRUE を返す (両方でも一つ)。
- 隠れた一覧の LVM_GETISEARCHSTRINGA は、打った直後でも 0。

## 活性の持ち主から、持つポップアップへの SetFocus (guest/setfocuspopup.golden、CI の Windows)

- ポップアップの WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOMOVE)、持ち主の WM_WINDOWPOSCHANGING (SWP_NOACTIVATE を足す)、ポップアップの WM_WINDOWPOSCHANGED (SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE を足した今の長方形) の順で手前に出してから、活性を移す。

## CS_PARENTDC の子の DC の切り抜き (guest/parentdc.golden、CI の Windows、2026-12-27)

- クラスが CS_PARENTDC の子の GetDC と BeginPaint の DC は、親のクライアント全体 (子の座標) で切り抜く。親の CS_OWNDC・CS_CLASSDC・WS_CLIPCHILDREN は関わらない。
- 子が WS_CLIPSIBLINGS か WS_CLIPCHILDREN を持てば自分のクライアントだけ。一部を無効にした BeginPaint の DC は更新する長方形。
- Button・Static・Edit・ComboBox・ScrollBar・ListBox の子も親のクライアント全体 (GetClassInfoW の様式は Button・ComboBox が 0x8B、他が 0x88)。#32770 の子は自分だけ (様式 0x808)。

## WH_GETMESSAGE のフックの文字種、WaitForInputIdle、WINNLSGetEnableStatus (guest/hookw)

- WH_GETMESSAGE のフックは、文字のメッセージの wParam を掛けた関数 (SetWindowsHookExA か W) の文字種で見る。取り出す関数の答えは
  フックの文字種によらない。U+3042 を W で投げると、A のフックは `?` (0x3F) を、W のフックは 0x3042 を見る。
- 自分のプロセスの WaitForInputIdle は、ウィンドウを作った後も WAIT_FAILED と ERROR_NOT_GUI_PROCESS。NULL は ERROR_INVALID_HANDLE。
- 1252 の設定の WINNLSGetEnableStatus は FALSE と ERROR_CALL_NOT_IMPLEMENTED。

## シェルのウィンドウとポインターの機器 (guest/shellwin.golden、CI の Windows、2026-12-31)

- GetShellWindow は他のプロセスの、クラス `Progman`・題 `Program Manager` の見えるウィンドウを返し、最後のエラーは変えない。FindWindowA はクラス (大文字と小文字を区別しない)、題、両方のどれでも同じハンドルを返す。
- ポインターの機器の無い機械の GetPointerDevices は、入れ物が NULL なら数に 0 を書いて TRUE、入れ物があれば数 (0 でも 10 でも) を変えずに FALSE と 15299、数の番地が NULL なら ERROR_INVALID_PARAMETER。
- GetPointerInfo は番号 0・1・2・0x10000 のどれも、何も書かずに FALSE と ERROR_INVALID_PARAMETER。

## MessageBoxEx と MessageBoxIndirect (guest msgboxex)

- MessageBoxExA・W の言語の番号は、英語版の Windows では箱を変えない (0・0x409・0x411・0x407 とも英語のボタンと、題が NULL なら Error)。
- MessageBoxIndirectA・W は MSGBOXPARAMS の cbSize を見ない (0・36・44 でも同じ箱が出て 1 を返す)。
- 本文と題の HIWORD が 0 の番地は hInstance の文字列の資源の番号。無い番号は空の文字列になり、題でも "Error" にならない。

## DrawTextExA・W (guest/drawtextex.golden、CI の Windows)

- DRAWTEXTPARAMS の cbSize が 20 でなければ 0 と ERROR_INVALID_PARAMETER で、長方形と uiLengthDrawn は変えない。
- 左右の余白は画素で長方形の幅に足し (負なら引く)、折り返しは幅から余白を引いた残りで行う。残りが無ければ 1 で何も書かない。
- iTabLength は DT_TABSTOP があるときだけ働き、平均の文字の幅の倍数の間隔になる (0 は 8 倍)。成功すれば uiLengthDrawn は文字の数。
- 長さ 0 は、A 版が 0、W 版が 1 を返して何も書かない。

## SetWindowLongW の GWL_EXSTYLE と隠れた親の中の子 (guest/exedge.c)

- WS_EX_CLIENTEDGE の付け外しは、渡した値のまま変わる。クライアントの大きさは SetWindowPos の SWP_FRAMECHANGED まで変わらない。
- スクロールバーの様式の無い子は、最後のエラーが ERROR_INVALID_HANDLE になる。
- スクロールバーの様式のある子は、プロセスで初めて縁を付け外ししたときだけ最後のエラーが 0 になり、後は変わらない (WS_VISIBLE の有無によらない)。

## TrackPopupMenuEx (guest/menuex.golden、CI の Windows)

- TPMPARAMS の cbSize が 20 でなければ、メニューを開かずに 0 と ERROR_INVALID_PARAMETER。
- 避ける長方形を見ないで置いてから (右の端は画面に寄せ、下の端は作業の領域、指した点が作業の領域の下なら画面で、超えれば上に開く)、重なれば TPM_VERTICAL が無ければ横、あれば縦に動かす。左 (上) 揃えは長方形の右 (下) を先に、右 (下) 揃えは左 (上) を先に試し、入らなければ反対の側。
- 開いた呼び出しの後の最後のエラーは 0。

## CreateWindowExA の子のウィンドウの位置と大きさ (guest/childdef.c)

- x が CW_USEDEFAULT なら x と y は 0、cx が CW_USEDEFAULT なら cx と cy は 0 になる (CREATESTRUCT にも見える)。
- y だけが CW_USEDEFAULT なら、CREATESTRUCT の y は 0x80000000 のままで、ウィンドウの上は画面の -32768 になる。
- 負の大きさ (x が指定された cy の CW_USEDEFAULT も) は CREATESTRUCT に渡したまま見え、ウィンドウの大きさは 0 になる。

## 子と孫のあるウィンドウの ShowWindow (guest/showtree.golden、CI の Windows)

- 見える子と孫のある隠れたウィンドウを ShowWindow で見せると、子と孫へは何も送らず、後の WM_PAINT の BeginPaint で WM_NCPAINT (1) と WM_ERASEBKGND を親から順に送る。

## 見える持ち主のある隠れた窓の子への SetFocus

持ち主が活性のとき、持ち主が WM_NCACTIVATE と WM_ACTIVATE (0) を受け、持たれる窓だけが WM_WINDOWPOSCHANGING の後で活性になる。WM_ACTIVATEAPP と持ち主の WM_WINDOWPOSCHANGING は届かない (`guest/hidowner.golden`)。

## 見える子の大きさと位置を替える

親は WM_ERASEBKGND で消して描き直す。WS_CLIPCHILDREN の親の中で広げた子は、親の後に子の WM_NCPAINT と WM_ERASEBKGND も送る。他の親の中で広げた子は次の WM_PAINT で枠と中を描く。縮めた子と、大きさを変えずに動かした子は WM_PAINT を受けない。孫は何も受けない (`guest/movetree.golden`)。

## 見える一番外の窓の大きさと位置を替える

MoveWindow と SetWindowPos は同じ列で、子と孫は何も受け取らずに共に動く。大きさを替えると WM_NCCALCSIZE・WM_NCPAINT・WM_ERASEBKGND を送り、広げた窓だけが後で WM_PAINT を受ける。位置だけなら描かない (`guest/topsize.golden`)。

## 画面の構成を問う関数

CI の仮想機 (windows-2025、画面は一つ 1024x768、64 Hz) で測った (guest/dispcfg.c)。
アダプターの LUID は起動ごとに違うので、sake は DXGI と同じ画面のアダプターの LUID を使う。名前と装置の口は EnumDisplayDevices と同じ仮想機のもの。

- 旗は下の三つのビット (全部 1・有効 2・データベース 4) がちょうど一つ。0x10 (仮想の形) と 0x20 は足せる。三つのビットが合わなければ 87。
- GetDisplayConfigBufferSizes: 番地が NULL なら 87 で何も書かない。旗が悪ければ経路の数を 0 にする。仮想の形は形の数を 3 と答える (QueryDisplayConfig が書くのは二つ)。
- QueryDisplayConfig: データベースの問いは種類の置き場所が要り、他の問いは置き場所があると 87。データベースで置き場所が NULL なら最後のエラーが 998。
  形の入れ物が足りなければ 122 で、入る形と経路を書く。入らない形の番号の欄は書かず、経路の周波数は形のもの (-2/-2) のまま。
- 元の形は大きさ・画素の形・位置の 5 語だけを書き、共用体の残りは書かない。
- DisplayConfigGetDeviceInfo: NULL は 31、大きさが違えば 87、知らない大きな種類は 87。元の名は LUID か番号が違えば 31、出力の名とアダプターの名は LUID が違えば 87。
  アダプターの名は番号を見ない。高度な色の照会は下の 4 ビットだけを 0 にする。
- 測っていない旗の組・照会の種類・出力の番号は扱わない。

## GetDCEx

CI の Windows で測った (guest/dcex.c)。

- DCX_CACHE が無ければ 0 (CS_OWNDC でも CS_CLASSDC でもないウィンドウには持つ DC が無い)。最後のエラーは変えない。
- DCX_CACHE の DC はクライアント、DCX_WINDOW を足すと全体。DCX_CLIPCHILDREN は見える子の所を除く。
- DCX_INTERSECTRGN と DCX_EXCLUDERGN の領域は画面の座標で、呼んだ後は呼び手の物でなくなる (DeleteObject が 0)。旗の無い呼び方の領域は見ず、残る。
- DCX_LOCKWINDOWUPDATE・DCX_VALIDATE・DCX_NORESETATTRS・0x10000 は描ける所を変えない。隠れたウィンドウは何も描けない。
- 無いウィンドウは 0 と 1400。NULL は画面の DC。
- 測っていない旗、子の DCX_PARENTCLIP、重なる兄弟のある DCX_CLIPSIBLINGS、CS_OWNDC・CS_CLASSDC のウィンドウは扱わない。

## DrawFrameControl の押しボタンとスクロールの矢印

guest/drawframe.c (x64 は guest/x64drawframe.c) の記録。

- 面は DrawEdge の EDGE_RAISED で、DFCS_PUSHED と押しボタンの DFCS_CHECKED は EDGE_SUNKEN。押しボタンは BF_SOFT の縁。
  DFCS_FLAT は BF_FLAT、DFCS_MONO は BF_MONO の縁で、中はどれも COLOR_3DFACE。
- DFCS_CHECKED の押しボタンの中は、DC の座標の x + y が奇数の画素が COLOR_3DHILIGHT の市松。
- 矢印はスクロールバーの矢印と同じ形で、DFCS_PUSHED は右下へ 1 画素ずれる。DFCS_INACTIVE は押していてもずれず、
  COLOR_3DHILIGHT を 1 画素右下に、COLOR_3DSHADOW を元の位置に描く。DFCS_HOT の矢印は COLOR_HOTLIGHT。
  押しボタンは DFCS_INACTIVE と DFCS_HOT で変わらない。
- 縁の内側が空になる矩形 (短い辺が 4 以下) は、描いたうえで FALSE。DFCS_ADJUSTRECT は内側の矩形を返す。
- 描けた矢印は LastError を 0 にする。押しボタンは、プロセスの最初の呼び出しの後は LastError を変えない。
- DFCS_SCROLLSIZEGRIP と DFCS_SCROLLSIZEGRIPRIGHT の絵は文字の形のように大きさごとに違う。一辺ごとに測る必要がある。
  sake はこの二つ、一辺が 18 以上の矢印、他の種類と状態を `FrameControlState` で拒む。

## SetWindowRgn と GetWindowRgn

guest/windowrgn.c (x64 は guest/x64windowrgn.c) の記録。

- SetWindowRgn は WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED を送る。旗は 0x01001837 (描き直さないときと、
  隠れたウィンドウの WM_NCCALCSIZE から後は SWP_NOREDRAW を足した 0x0100183F)。
- 見えるウィンドウを描き直すと、新しく見える所があるときだけ、その前に WM_NCPAINT (領域は古い領域と新しい領域の違う所。
  ウィンドウの全体なら 1) と WM_ERASEBKGND を送り、新しく見える所を更新の領域にする。最上位のウィンドウを空の領域にすると全体を描き直す。
  InvalidateRect の更新の領域は領域で狭めない。
- 子では、違う所を親の更新の領域にして、親へ先に WM_ERASEBKGND を送る。子に領域を置くと最後のエラーは 6 になる (外すと変わらない)。
- 成功すると渡した領域のオブジェクトは消える。領域でないハンドルは 0 で最後のエラーを変えない。無いウィンドウは 0 と 1400。
- GetWindowRgn は置いた領域をそのまま写して種類を返し、領域の無いウィンドウは ERROR (0) で最後のエラーを変えない。
- DC の描ける所と WindowFromPoint は領域で切れる。子は親の領域の外に出ない。WS_CLIPCHILDREN の親は子の領域だけを除く。
  領域はウィンドウの左上からの座標で、移しても大きさを変えても残る。
- 扱わない: ゲストのクラスでないウィンドウ、クライアントの外のあるウィンドウ、隠れた子、子を切り抜かない親の子、見える兄弟か子の
  ある子、見える子のある最上位のウィンドウの描き直し、子の空の領域、一部だけの領域から空の領域への描き直し。

## 同じスレッドの二つ目のトップのウィンドウ (guest/twotop.golden、808、2027-01-01)

- 活性を移すとき、他の組のウィンドウと重ならないウィンドウは WM_NCPAINT と WM_ERASEBKGND を受けない。
- 持ち主を隠すと、順が変われば組の他のウィンドウも WM_WINDOWPOSCHANGED (旗 0x1813) を受ける。
- 作ったばかりの持たれるウィンドウを初めて見せると、WM_WINDOWPOSCHANGED の旗に SWP_NOZORDER が付く。
- 活性のウィンドウを壊すと、見える持ち主が無ければ、順で前から初めの見える (壊すウィンドウに持たれない) ウィンドウが、
  SetActiveWindow と同じ列で活性を受け取る。順の中の隠れたウィンドウの WM_WINDOWPOSCHANGED の旗には SWP_NOREDRAW が付く。
- CI の実機は前面を取れず、WM_NCACTIVATE が 0 で、隠すときに活性が移らない。golden は前面を取れた 808 のもの (guest/windows-2025/twotop.diff)。

## ShowOwnedPopups (guest/showowned.golden、808、2027-01-01)

- 持たれるウィンドウへ前から順に WM_SHOWWINDOW を送る。隠すときは見えるものへ lParam 1 (SW_PARENTCLOSING)、見せるときは持ち主の都合で隠したものへ lParam 3 (SW_PARENTOPENING)。隠すのと見せるのは DefWindowProc で、隠す列は SW_HIDE、見せる列は SW_SHOWNOACTIVATE と同じ。
- アプリが ShowWindow で隠した持たれるウィンドウは、ShowOwnedPopups では見せない。
- 活性の持たれるウィンドウを隠すと、見える持ち主が活性を受け取る。組の順は変わらず、持ち主は描き直されない。持たれるウィンドウを隠しても持ち主は WM_PAINT を受けない。
- 隠れた持たれるウィンドウを SW_SHOWNA で見せると、同じ持ち主の他のウィンドウより前に出る。WM_WINDOWPOSCHANGED は自分だけが受ける。
- 持ち主の持たれるウィンドウを活性にしたあと持ち主が活性を受け取っても、IME のウィンドウは持たれるウィンドウのすぐ上に残る。
- 活性のウィンドウを壊すと、順で前の見えるウィンドウの組で最後に活性だったウィンドウが活性を受け取る。
- CI の実機は前面を取れず、活性が持ち主へ移らない。golden は前面を取れた 808 のもの (guest/windows-2025/showowned.diff・x64showowned.diff)。

## DrawEdge の対角線の縁 (guest/drawdiag.golden・drawslope.golden、CI の Windows、2027-01-01)

- 辺の指定が左と上だけ、か右と下だけなら左上から右下への線、他は左下から右上への線。線は長い辺を短い辺で割った商の画素を一段とし、短い辺の長さの段を進む (45 度とは限らない)。
- 外の一重を引くと横を一段の幅、縦を一段の高さだけ縮め、内の一重を引く。上の指定があれば左の辺、無ければ右の辺が動き、右の指定があれば上の辺、無ければ下の辺が動く。BF_ADJUST の返す矩形はこの縮め方だけで決まり、辺の指定の有無によらない。
- 下の指定があれば影の色、無ければ光の色。辺の指定が無くても戻り値は TRUE。
- BF_MIDDLE は残った矩形の線の片側を塗る。段の高さが 1 か左上からの線では上の指定が右側、急な線では左の指定が無いのが右側。急な線の左側だけは段の届かない行も幅いっぱいに塗り、他は段の数の行まで塗る。
- 幅か高さが 0 以下なら何も描かない (対角線でない縁と違い、辺を入れ替えない)。

## DrawFrameControl の大きさを変えるつまみ (guest/drawgrip.golden、CI の Windows)

- DFC_SCROLL の DFCS_SCROLLSIZEGRIP (8) と DFCS_SCROLLSIZEGRIPLEFT (0x10)。矩形の全体を COLOR_3DFACE で塗り、短い辺を一辺にした正方形を右下に置いて斜めの線を描く。TRUE を返し、最後のエラーは 0。幅か高さが 0 以下なら何も描かず FALSE (最後のエラーは変えない)。
- 線の並びは一辺ごとに違う (一辺 1 から 17 を測った)。一辺 1 と 2 は矩形の外にも描く。左向きは 4 以下で斜めの線にならない。

## 持ち主の持ち主がある組 (guest/showchain.golden、日本語版 Windows 11)

- ShowOwnedPopups は、相手を持ち主に辿る全てへ WM_SHOWWINDOW を送る (直の持ち主でないものも含む)。
- 組の Z 順の知らせは、持ち主を辿った一番上のウィンドウと、それを辿る全て。前からの順で、一番上の持ち主が終わり。
- 隠れた持たれるウィンドウを見せると、それを持つ見えるウィンドウと自分が組の中で前へ出て、それらが WM_WINDOWPOSCHANGED を受ける。
- 持たれるウィンドウを隠しても、持ち主を辿った先は描き直さない。
- CI の Windows は前面になれず、活性の持たれるウィンドウを隠しても活性が移らない (guest/windows-2025/showchain.diff)。

## DrawFrameControl のチェックボックス (guest/drawcheck.golden、CI の Windows)

- DFC_BUTTON の DFCS_BUTTONCHECK と DFCS_BUTTON3STATE は、矩形の短い辺を一辺にした正方形を中ほどに置く (端数は切り捨て)。TRUE を返し、最後のエラーは 0。幅か高さが 0 以下なら何も描かず FALSE。
- 箱は、外側の上と左が COLOR_3DSHADOW、下と右が COLOR_3DHILIGHT。内側の左が COLOR_3DDKSHADOW、下が COLOR_3DLIGHT。内側の上の線は一辺 9 から、右の線は一辺 8 から。一辺 1 は一辺 2 の箱。FLAT と MONO は全ての線が COLOR_WINDOWFRAME。
- 中は COLOR_WINDOW (PUSHED と INACTIVE は COLOR_3DFACE)。印は COLOR_WINDOWTEXT (INACTIVE と三状態は COLOR_3DSHADOW) で、形は一辺ごとに違う (1 から 19 を測った。20 からは箱の中に塗らない画素ができるので扱わない)。
- 三状態の印のある中は、3DFACE と 3DHILIGHT の市松。色を替えて COLOR_3DHILIGHT が白でないときは市松でなく COLOR_3DHILIGHT の一色になる (sake は色を替えられないので市松だけ)。

## DrawFrameControl のラジオボタン (guest/drawradio.golden、CI の Windows)

- DFC_BUTTON の DFCS_BUTTONRADIO は、チェックボックスと同じ正方形に描く。TRUE を返し、最後のエラーは 0。
- 丸い縁の色はチェックボックスの箱と同じ層 (3DSHADOW・3DDKSHADOW・3DLIGHT・3DHILIGHT、FLAT と MONO は全て WINDOWFRAME)。中は COLOR_WINDOW (PUSHED と INACTIVE は 3DFACE)、印は COLOR_WINDOWTEXT (INACTIVE は 3DSHADOW)。
- 形は一辺ごとに違う (1 から 19 を測った)。小さい一辺では正方形の左上の一画素外にも塗る。

## DrawFrameControl のメニューの印 (guest/drawmenu.golden、CI の Windows)

- DFC_MENU の DFCS_MENUARROW・MENUCHECK・MENUBULLET・MENUARROWRIGHT は、矩形を白で塗り、黒で印を置く。システムの色 9 色を替えても、DC の文字と背景の色を替えても、白と黒のまま。TRUE を返し、最後のエラーは 0。幅か高さが 0 以下なら何も描かず FALSE で、最後のエラーは変えない。
- 状態の旗 (INACTIVE・PUSHED・CHECKED・HOT・ADJUSTRECT・FLAT・MONO) は一つずつ試してどれも絵を変えず、ADJUSTRECT でも矩形は変わらない。旗を二つ以上組んだものは扱わない。
- 形は短い辺ごとに違う。置く正方形の上端は (高さ - 短い辺) / 2 下、左端は (幅 - 短い辺) / 2 右 (切り捨て) で、短い辺が 12 未満かつ幅が 12 以上なら 1 画素左。一辺 1 と 2 では矩形の外にも黒を置く。
- 測ったのは幅と高さが 22 まで。それより大きい矩形は扱わない。

## DrawFrameControl のキャプションのボタン (guest/drawcaption.golden、CI の Windows)

- DFC_CAPTION の閉じる・最小化・最大化・元に戻す・ヘルプは、押しボタン (DFCS_BUTTONPUSH) と同じ面を塗ってから COLOR_BTNTEXT で記号を置く。TRUE を返し、最後のエラーは 0。
- 状態の旗は押しボタンと同じ面になる。記号は、PUSHED で右下へ 1 画素、INACTIVE は 3DHILIGHT を右下に 3DSHADOW を元の位置に、HOT は COLOR_HOTLIGHT (スクロールの矢印と同じ)。CHECKED は記号をずらさない。
- 記号は短い辺ごとに違う絵を、矩形の中ほどの正方形 (端数は切り捨て) に置く。短い辺が 5 未満なら無い。1x1 の閉じるボタンだけは FALSE でも最後のエラーが 0 になる。
- 測ったのは幅と高さが 22 まで。それより大きい矩形は扱わない。

## タッチ・ジェスチャー・ペン・画面の回転 (guest/touchask.golden)

触れる装置もペンも傾きの検出器も無い Windows で測った。

- 入力とジェスチャーのハンドルは一つも無い。CloseTouchInputHandle・CloseGestureInfoHandle は NULL だと最後のエラーを変えずに FALSE、他は ERROR_INVALID_HANDLE。GetTouchInputInfo は大きさが 40 でないか数が 0 か入れ物が NULL なら ERROR_INVALID_PARAMETER、GetGestureInfo は NULL か大きさの欄が 48 でなければ同じで、他は ERROR_INVALID_HANDLE。
- SetGestureConfig はウィンドウを最初に確かめる (デスクトップも ERROR_INVALID_WINDOW_HANDLE)。大きさ 12・数 1 以上・番地ありで、番号は 0〜7。書ける旗は 0・3・5〜7 が 0x1、4 が 0x1F、1・2 は無し。受けると止めるの両方に同じ旗は書けず、「全て」(0) は旗が要る。二つ以上並べるときは番号が重ならず、0 を含まない。
- 番号のポインターは一つも無く、ほとんどの GetPointer* は ERROR_INVALID_PARAMETER。GetPointerTouchpadInfo と History は ERROR_NOT_SUPPORTED、SkipPointerFrameMessages は番号 0 以外が ERROR_ACCESS_DENIED。GetPointerDeviceProperties は数の受け取り先と装置があれば ERROR_INVALID_HANDLE。
- GetPointerDeviceRects は INVALID_HANDLE_VALUE と二つの入れ物だけ成功し、主な画面の HIMETRIC (96 DPI、切り捨て) と画素の長方形を書く。
- 回転の好みは 0〜15 を覚えて読み返せる (初めは 0)。GetAutoRotationState は AR_NOSENSOR (0x10)。

## 形式名と配列名の W 版、NotifyWinEvent (guest/appask.golden)

- GetClipboardFormatNameW は大きさを字で数え、終端を含めて収まるだけ写して書いた字の数を返す。0 と 1 は ERROR_INSUFFICIENT_BUFFER、負は ERROR_NOACCESS。定義済みと 0xC000 未満の番号は ERROR_INVALID_PARAMETER、登録の無い番号は ERROR_INVALID_HANDLE。
- GetKeyboardLayoutNameW は "00000409" を書く。
- NotifyWinEvent はウィンドウが無くても最後のエラーを変えない。sake には SetWinEventHook が無いので、知らせを受ける相手はいない。SetWinEventHook を足すときは、ここで知らせを届ける。

## 重なる子の切り抜き (guest/clipsib.golden、CI の Windows、2027-01-02)

- 子は並びの下に足され、先に作った子が上になる。
- WS_CLIPSIBLINGS の子の DC は上の見える兄弟のウィンドウの長方形を除く。クライアントの全体を覆わない兄弟があると GetClipBox は COMPLEXREGION を返し、囲む長方形はクライアントのまま。塗っても描き直しても上の兄弟の画素は変わらない。
- WS_CLIPSIBLINGS の無い子は上の兄弟の上にも描く。

## 中央に寄せて折り返す DrawTextA (guest/wrapalign.golden、CI の Windows、2027-01-02)

- 旗 0x11 の折り返した行は、終わりの空白とタブを除いた幅で中央に寄せ、背景もその幅に塗る。並びの終わりと改行の行は全体の幅。
- DT_RIGHT と DT_WORDBREAK は、長方形より広い語の前に空の行が入ることがあり、規則が分かっていないので受け付けない。
