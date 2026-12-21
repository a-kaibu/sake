# comctl32 の実機の測定

## 平らなスクロールバー (guest/flatsb.golden、808、2026-12-21、体験版 b502)

コモンコントロール版 6 の manifest を持つ実行ファイルで、隠れた太い枠のフォーム (様式 0x06CA0000) に対して。

- InitializeFlatSB は 1 を返す (NULL のウィンドウでも、二度目でも)。最後のエラーも様式も変えず、メッセージも送らない。
- FlatSB_SetScrollProp は InitializeFlatSB の前も後も、どの番号でも 0。最後のエラーを変えない。
- FlatSB_SetScrollInfo (fMask 0x17、最小と最大 0) は user32 の SetScrollInfo と同じ答えになる: 0 を返し、様式も客領域も変えない。
  - スクロールバーの情報の無いウィンドウでは、縦なら情報を作って最後のエラーを 0 にする。GetScrollInfo はその棒に範囲 0..0・ページ 1 (渡したページが 0 なら 0)、もう一方に既定の範囲 0..100・ページ 0 を答える。
  - 情報が在るときに、もう一方の棒へ同じ空の範囲を置くと、情報ごと無くなり最後のエラーは ERROR_NO_SCROLLBARS (0x5A7)。同じ棒へもう一度なら残って 0。
- 初めの FlatSB_SetScrollInfo は WM_GETICON (2・0・1) を一度だけ送る (題名の欄のアイコンの一度の尋ね)。
- 版 6 の comctl32 は 5.82 に無い TaskDialogIndirect なども export する。sake は 5.82 の一覧だけを持つので、版 6 を求める実行ファイルが一覧に無い名前を尋ねたら、無いとは答えずに止める。
