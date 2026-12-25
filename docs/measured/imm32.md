# imm32 (IME の入力文脈) の測定

## IME の開閉・変換の状態・変換中の文字のフォント (imestatus.ja-golden、808 実機、2026-12-22、体験版 4025)

- 既定の入力文脈の始めは、閉 (0)、変換の状態 0x19 (ひらがな・全角・ローマ字)、文の状態 8 (句の変換)。
- ImmSetOpenStatus は渡した値のまま覚える (2 を渡せば ImmGetOpenStatus は 2)。
- 値が変わるときだけ、フォーカスのウィンドウへ WM_IME_NOTIFY を同期で送る: 開閉 8、変換の状態 6、文の状態 7 (両方なら 6、7 の順)。
  ImmSetCompositionFontA は同じ値でも 10 を送る。手続きに入るとき最後のエラーは 0 で、状態は全て替わっている。フォーカスが無ければ送らない。
- 五つとも成功すれば最後のエラーは 0。NULL の入力文脈は、替える三つが FALSE と ERROR_INVALID_HANDLE、問う二つは 0 で最後のエラーを変えない。
- 808 の MS-IME は他に、最初の一度だけ WM_IME_NOTIFY の 0xF (IMN_PRIVATE) を送り、登録したメッセージ MSUIM.Msg.Private を投函する
  (IME ごとに違うので記録から除いた)。
- 日本語版 Windows の WM_IME_SETCONTEXT の既定の処理は、このウィンドウへ WM_IME_NOTIFY を送らない。

## ImmGetContext・ImmAssociateContext・ImmReleaseContext (immctx.golden、2026-12-20)

英語版 Windows (CI) と日本語版 Windows (808) で同じ出力。

- ImmGetContext(自分のウィンドウ) は NULL でない入力文脈 (スレッドの既定) を返し、最後のエラーは変えない (1234 のまま)。
- ImmAssociateContext(ウィンドウ, NULL) は前の入力文脈 (既定) を返し、最後のエラーを 0 にする。
  - もう一度外すと NULL を返し、最後のエラーは変えない (付け替えが起きないときは変えない)。
  - 外した後の ImmGetContext は NULL。
- ImmAssociateContext(ウィンドウ, 前の入力文脈) は NULL (前は外していた) を返し、最後のエラーを 0 にする。後の ImmGetContext は付け直した入力文脈。
- ImmReleaseContext は TRUE を返し、最後のエラーは変えない。同じ入力文脈を二度返しても TRUE。
- ImmAssociateContext(NULL, NULL) は NULL を返し、最後のエラーは変えない。

## 既定の IME のウィンドウ (guest/immwnd.golden、808、2026-12-21、体験版 47d8)

- ImmGetDefaultIMEWnd(NULL) は、スレッドにウィンドウを作る前は NULL、作った後はクラス "IME"・様式 0x8C000000 のそのスレッドのウィンドウ。どのウィンドウ・NULL・入力文脈を外したウィンドウで問うても同じハンドルで、最後のエラーは変えない。
- そこへの SendMessageW の WM_IME_CONTROL (IMC_CLOSESTATUSWINDOW 0x21・IMC_OPENSTATUSWINDOW 0x22) は 0 を返し、最後のエラーは 0。
- SendMessageW(NULL, ..) は 0 で ERROR_INVALID_WINDOW_HANDLE。

## 既定の IME のウィンドウと入力文脈の状態 (imewnd.golden・imewnd.ja-golden、CI と 808、2026-12-22、体験版 2037)

- ImmGetDefaultIMEWnd は、ウィンドウを作る前と全て壊した後の NULL には NULL。ウィンドウがあれば NULL でも自分のどのウィンドウでも (WM_CREATE の中でも) 同じウィンドウ。最後のエラーは変えない。無いウィンドウは NULL と 1400。
- そのウィンドウへの WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW (0x21) と IMC_OPENSTATUSWINDOW (0x22) は 0 で、最後のエラーは 0。自分のウィンドウには何も届かない。
- 初めは閉じていて文の方式は 8。変換の方式は CI が 1、808 が 0x19。NULL でない入力文脈なら、読むのも書くのも最後のエラーは 0。
- NULL の入力文脈は、書けば FALSE と 6、読めば 0 で最後のエラーを変えない (方式の番地へも書かない)。
- 値が変わり、ウィンドウにフォーカスがあるときだけ WM_IME_NOTIFY が届く: 開け閉めは 8、変換の方式は 6、文の方式は 7 (両方なら 6・7 の順)。lParam は 0、受けるときの最後のエラーは 0。同じ値なら TRUE だけ。
- 状態の窓を閉じた後にフォーカスを得ても WM_IME_NOTIFY は来ない (CI の windows-2025 と 808 は、閉じなくても来ない)。
- 枠の無いポップアップの ShowWindow(SW_SHOW) も、WM_SHOWWINDOW の後で最後のエラーを 0 にする。
