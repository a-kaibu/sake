# winmm の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## mciGetErrorStringA (guest/mcierror.golden、文は CI の英語版 Windows、番号の範囲は 808、2026-12-21、体験版 2199)

- 文は winmm の文字列の資源をそのまま写す。0x100 より前は waveOut の文、0x200 からは MCI の言葉、0x401 から後ろにも文がある。
- 高いワードが 0 でなければ、低いワードに依らず 0x116 の文 (ドライバのエラー)。
- 文の無い番号は空の文字列を書いて FALSE。最後のエラーは、資源の同じ 16 個の組に文が一つでもあれば変わらず、無ければ 0x716。
- 大きさが足りなければ終わりの 0 を含めて収まるだけ写して TRUE。大きさ 1 は空の文字列で FALSE。大きさ 0 は終わりの 0 を付けずに文を全て写して TRUE。出力 NULL は FALSE。

## メモリの RIFF を読む mmio (guest/mmiomem.golden・mmiofirst.golden・mmiolate.golden、808、2026-12-21、体験版 113f)

- mmio の関数のプロセスで最初の呼び出しは最後のエラーを 0 にする (先に timeGetTime を呼んでいても同じ)。空でない名前の最初の
  MMIO_TOUPPER は ERROR_SXS_KEY_NOT_FOUND (0x36b7) にする。他は変えない。
- mmioOpenA('MEM '): wErrorRet だけを 0 にし、MMIOINFO の他の欄は書かない。
- mmioDescend: 塊の頭の 8 バイトを ckid・cksize の欄へ直に読むので、途中で切れたファイルでは読めた分だけ欄が変わる。中身の始まりを
  書いた後で親の終わりと比べ、(中身の始まり - 8) が親の中身の終わり以後なら MMIOERR_CHUNKNOTFOUND (0x109) で fccType は変えない。
  RIFF・LIST は次の 4 バイトが fccType、他は 0。違う塊は後ろへ飛ばし、入れ物の終わりを越えれば MMIOERR_CANNOTSEEK (0x107)。
  NULL の番号は dwFlags だけを 0 にして 0x102。
- mmioAscend: 中身の始まり + 偶数に切り上げた大きさ (0xFFFFFFFF は回って 0)。31 ビットを越えれば 0x110、入れ物の終わりを越えれば
  0x107 で、どちらも位置は動かない。
- mmioRead: 負の数は 0、NULL の番号は -1。mmioClose の NULL は 5。
- mmioStringToFOURCCA: 4 文字に足りない所は空白、4 文字を超えた所は見ない。MMIO_TOUPPER は先頭の 4 文字を大文字にする。

## 動画の再生 mciSendCommandA (guest/mcistop.golden・mcivideo.golden、808、2026-12-21、体験版 7766)

- MCI_OPEN (種類 mpegvideo と名前): 番号は 1 で、閉じれば同じ番号をまた使う。無いファイルは MCIERR_FILE_NOT_FOUND (0x113) で番号も書く。知らない
  種類は 0x107 で番号は 0。成功は 0。
- 映すウィンドウ (クラス VideoRenderer、様式 0x50000000) は、別のスレッドの、渡したウィンドウの子。MCI_WINDOW で現れ、MCI_CLOSE で消える。
  渡したウィンドウが見えていれば MCI_WINDOW が隠し、MCI_PLAY が見せる。枠と背景は、見せる間に WM_NCPAINT と WM_ERASEBKGND で描く。
- 終われば MM_MCINOTIFY (1)、待つ間に MCI_STOP・MCI_PLAY・MCI_CLOSE が来れば MM_MCINOTIFY (4)。
- MCI_CLOSE: 渡したウィンドウが見えていれば WM_ERASEBKGND が届く。親は活性とフォーカスを映すウィンドウへ失い
  (WM_NCACTIVATE (0)・WM_ACTIVATE (0)・WM_ACTIVATEAPP (0)・WM_KILLFOCUS・WM_IME_SETCONTEXT (0))、並べ替えの WM_WINDOWPOSCHANGING の後で
  取り戻す (WM_ACTIVATEAPP (1)・WM_NCACTIVATE・WM_ACTIVATE (1)・WM_IME_SETCONTEXT (1)・WM_SETFOCUS)。先に渡したウィンドウを隠していれば、
  渡したウィンドウには何も届かず、親に届くものは同じ。
- 親が見えないか前面でなければ、活性のやりとりは前面にいるアプリに左右される (sake は断る)。
- CI の実機 (Windows Server 2025) は前面を取れない: 取り戻すときの WM_NCACTIVATE の wParam は 0 で、並べ替えの WM_WINDOWPOSCHANGED が届かない
  (scripts/ci/windows-2025/mcivideo.diff)。他の順は同じ。

## 装置の数 (guest/oncewavein.golden、808、2026-12-22、体験版 35b2)

- waveOutGetNumDevs と waveInGetNumDevs は、合わせてプロセスで初めの一度だけ最後のエラーを 0 にし、以後は変えない。
