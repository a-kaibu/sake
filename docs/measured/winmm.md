# winmm の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## WAVE の装置 mciSendStringA・mciSendCommandA (guest/mciwave.golden、CI の Windows、2026-12-22)

- 番号は最も小さい空いている数。閉じれば同じ番号をまた使う。別名は大文字と小文字を区別しない。`"` で囲めば空白を含められる。
- 命令を読む段の誤りは最後のエラーを変えない: 空 0x10B、知らない動詞 0x105 (window と setaudio も)、名前無し 0x124、使っている別名 0x121、
  知らない旗 0x103、知らない項目か単位 0x122。旗の誤りより先に、開いていない別名 (0x107) を調べる。
- 装置へ届いた命令は、失敗しても最後のエラーを 0 にする。開いていない別名への命令は、プロセスで初めてのものだけが 0 にする。
- 開くとき: 無いファイル 0x113、知らない種類 0x107、音の装置が無い 0x146 の順に調べる。構造体の形では、無いファイルと音の装置が無いときも
  使うはずだった番号を書く。
- 長さはミリ秒なら最も近い整数 (22050 Hz の 2000 フレームは 91)。位置は長さを越えられず (0x11A)、終わりまで鳴らせば終わりに残る。
- 知らせは MM_MCINOTIFY。鳴らし直すか止めれば、待っていた知らせが 4 で届き、終われば 1。`stop notify` は直ちに 1。
- 止まっているときの resume は 0x12E。二度目の pause は 0。
- 構造体の形で要る旗が無ければ 0x111、装置に無い項目は 0x112、録音の装置の番号は 0x148、無い単位は 0x125、知らない命令は 0x105。
- 答えの入れ物の決まりは答えの種類で違う。数は、短くても大きさ 12 に満たなければ空にして 0x10C。語 (mode・真偽・時の単位・装置の種類) と
  info product は収まるだけ書いて 0。info file は収まるだけ書いて 0x10C。大きさ 0 なら info は 0x10C、他は 0 で、W 版は初めの文字だけを 0 にし、
  A 版は触れない。W 版の info は、入れ物の終わりの文字も 0 にする。
- 開いていないファイルの名前への `play … wait` は、開いて鳴らして閉じ、最後のエラーを変えない。知らせを求めれば 0x12C。待たない play の間の、
  その装置への命令も最後のエラーを変えない。
- `close all` は、開いた装置があれば最後のエラーを 0 にし、無ければ変えない。

## mciGetErrorStringA (guest/mcierror.golden、文は CI の英語版 Windows、番号の範囲は 808、2026-12-21、体験版 2199)

- 文は winmm の文字列の資源をそのまま写す。0x100 より前は waveOut の文、0x200 からは MCI の言葉、0x401 から後ろにも文がある。
- 高いワードが 0 でなければ、低いワードに依らず 0x116 の文 (ドライバのエラー)。
- 文の無い番号は空の文字列を書いて FALSE。最後のエラーは、資源の同じ 16 個の組に文が一つでもあれば変わらず、無ければ 0x716。
- 大きさが足りなければ終わりの 0 を含めて収まるだけ写して TRUE。大きさ 1 は空の文字列で FALSE。大きさ 0 は終わりの 0 を付けずに文を全て写して TRUE。出力 NULL は FALSE。

## waveOut の説明・音量・番号・メッセージ (guest/waveinfo.golden、CI の Windows、2026-12-22、masu からの移植)

- 装置の引数には番号 0、WAVE_MAPPER、開いている HWAVEOUT を渡せる。閉じた HWAVEOUT は無い装置 (MMSYSERR_BADDEVICEID、waveOutGetID だけは MMSYSERR_INVALHANDLE)。
- 音の大きさはプロセスに一つで、waveOutSetVolume・ミキサーのどの線の音量のコントロール・DirectSound の音に共通 (音のセッションの大きさ)。語はそのまま覚え、装置を閉じても残る。ミキサーの値は左右の大きい方で、変えると左右とも同じ値になる。セッションの全体の大きさは左右の大きい方、チャンネルごとの大きさはその比。
- 音量の関数の成功は最後のエラーを 0 にする。装置を開いている間は初めの一度だけで、全て閉じるとまた 0 にする。
- waveOutGetDevCaps の成功の最後のエラーは、開いている装置があれば 0x36B7、無ければ 0。W 版の無い装置は 0、A 版の無い装置と、大きさ 0・NULL は変えない。
- waveOutGetDevCapsW は 84 より小さい大きさを断り、仮想の装置のときだけ位置 0x50 の語に 0x2E の旗を足す。A 版は大きさまでを写す。構造体より大きい大きさでは後ろのバイトも変わる。
- waveOutOpen の成功は最後のエラーを 0 にする。

## ファイル・手続き・メモリの mmio (guest/mmiowrite・mmiofile・mmioproc・mmiostep・mmiofail・mmioname・mmiowide の golden、CI の Windows、2026-12-22、masu からの移植)

- HMMIO の状態は MMIOINFO そのもの。mmioGetInfo は wErrorRet と予約の欄を 0 にして書き、mmioSetInfo は dwFlags・pchNext・pchEndRead・
  pchEndWrite だけを取り込む。
- 開く手続きは pIOProc、fccIOProc の符号、名前の拡張子 (`+` の前の 3 文字まで、大文字にする) の順に決まり、どれも無ければ 'DOS '。据えていない
  符号は 'DOS ' の手続きで開き、fccIOProc には渡した符号が残る。同じ符号を二度据えれば、探すと外すは新しい方から。
- 'DOS ' の手続きは相対の名前を SearchPath の順 (実行ファイルの所・現在の所・システムの所・PATH) に探す。MMIO_CREATE は CREATE_ALWAYS なので
  在るファイルでは ERROR_ALREADY_EXISTS が残る。共有の欄 (0x70) の 0 は両方を許す。
- mmioRead と mmioWrite は、入れ物の大きさより少ない分を入れ物で受け、入れ物以上の残りは手続きに直に渡す。初めの一回から失敗すれば -1、
  途中からならそこまでの数。入れ物のあるファイルの負の数の mmioRead は戻らない (sake は断る)。
- mmioSeek は入れ物の中 (読める終わりを含む) なら手続きを呼ばない。位置は符号つきで比べる。失敗すると手続きの位置も -1 と見なし、
  次の読み書きが位置を合わせ直す。
- mmioFlush・mmioClose・mmioSetBuffer・mmioAdvance は、書いたままの中身を一度に書き出す。書けた数が足りなければ MMIOERR_CANNOTWRITE (0x106) で、
  書いたままの印は残り、mmioClose はファイルを開いたままにする。
- mmioAdvance は次が一つも読めなければ MMIOERR_CANNOTREAD (0x105)、入れ物が無ければ MMIOERR_UNBUFFERED (0x10a)。旗は下の 2 ビットだけを見る。
- mmioCreateChunk は大きさの欄に渡された値のままの頭を書き、mmioAscend が中身の本当の大きさと違うときだけ書き直す。奇数の中身には 0 を
  一つ足す。
- メモリのファイルは、adwInfo の先頭が 0 なら伸びず、収まらない書き込みは何も写さずに -1。伸びる指定なら自分で確保した入れ物を伸ばす。
- mmioOpenW・mmioInstallIOProcW は A と同じ手続きの表を使い、手続きには ANSI の名前が届く。1252 に無い文字は似た文字になる
  (guest/bestfit.golden)。
- NULL の番号の答え: 位置と数を返す関数は -1、mmioDescend は 0x102、mmioCreateChunk と mmioAscend は 0x107、他は 5。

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
