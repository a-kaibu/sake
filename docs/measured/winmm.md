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
  (guest/windows-2025/mcivideo.diff)。他の順は同じ。

## 動画の一時停止・再開・状態 (guest/mcipause.golden、CI の Windows Server 2025、3 回同じ)

- MCI_PAUSE はどの状態からでも一時停止 (MCI_MODE_PAUSE) になる。MCI_RESUME は停止と一時停止から再生を始め (終わりの位置でも直後は再生)、
  再生中は何も変えない。
- MCI_PAUSE・MCI_RESUME に MCI_NOTIFY を付けると、待っている知らせを置き換え (2)、自分の知らせ (1) を直ちに届ける。付けなければ待っている
  知らせは残り、再生が終われば届く。
- 一時停止からの MCI_FROM の無い MCI_PLAY は、MCI_NOTIFY があれば待っている知らせを置き換え (2)、無ければ残す。他の MCI_PLAY は中断 (4)。
- MCI_STATUS_LENGTH は映像の絵の数、MCI_STATUS_POSITION は時刻に入るコマの番号 (絵の数まで)。

## 動画の時間の単位・状態・大きさ・能力 (guest/mciset.golden、CI の Windows Server 2025、3 回同じ)

- MCI_SET_TIME_FORMAT はミリ秒 (0) とコマ (3) を受け、1・2・9・10 と知らない値は MCIERR_UNSUPPORTED_FUNCTION。指定の無い MCI_SET も同じ。
- ミリ秒の長さは、最後の絵が出る時刻と音の終わりの遅い方までのミリ秒に 1 を足した整数。コマの長さは絵の数。
- コマの位置は、最初の絵の時刻からの時間に入る絵の間の数 (絵の数まで)。ミリ秒の位置は長さまで。
- 終わりまで再生した位置は、再生を始めた単位の終わり (ミリ秒なら長さ)。その後で単位を変えると、その時刻を換えた値になる。
- MCI_WHERE の元と行き先は (0, 0, 幅, 高さ)、指定が無ければ MCIERR_MISSING_PARAMETER。
- 復号器は並びの終わりの符号の無い動画の最後の 2 枚を出さないが、位置と長さは絵の数え方どおり。

## 装置の数 (guest/oncewavein.golden、808、2026-12-22、体験版 35b2)

- waveOutGetNumDevs と waveInGetNumDevs は、合わせてプロセスで初めの一度だけ最後のエラーを 0 にし、以後は変えない。

## 音の終端と WASAPI (guest/wasapidev.golden・wasapiclient.golden・wasapirender.golden・wasapiface.golden・wasapimods.golden、808、2026-12-22、3 回同じ、体験版 35b2)

- IMMDeviceEnumerator はプロセスに一つで、隠れた参照が一つ残る (手放しても 1)。最後のエラーは、方法のどれも変えない。例外は下に書く。
- IMMDeviceEnumerator・IMMDeviceCollection・IPropertyStore は IUnknown が同じポインタ。IMMDevice の IMMEndpoint と、IAudioClient・IAudioRenderClient の
  IUnknown は別のポインタで、参照の数を分け合う。
- EnumAudioEndpoints: 向き 3 以上、状態 0 と 0x10 以上は NULL を書いて E_INVALIDARG。GetDefaultAudioEndpoint: 役割 3 以上は出力先に触れず
  E_INVALIDARG、向き 2 以上は NULL を書いて E_INVALIDARG。呼ぶたびに新しい終端。GetDevice: 番号の形でない文字列は E_INVALIDARG、形の合う無い番号は
  0x80070490 (ERROR_NOT_FOUND)。
- OpenPropertyStore: 読む・書く・読み書きの使い方ごとに一つの項目を、終端が持ち続ける。同じ使い方で開けば同じポインタ、使い方 3 以上は E_INVALIDARG。
  GetValue は、機械の名前と付け根の名前で最後のエラーを 0 にし、終端の説明では変えない。
- Activate の成功は最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。文脈 1・4・0x17 は同じ答え。
- 混ぜる形式は 48000 Hz・2 チャンネル・32 ビットの浮動小数点 (WAVEFORMATEXTENSIBLE)。プロセスで初めの GetMixFormat と、初めに成功した Initialize は
  最後のエラーを 0 にする。
- 共有モードは、混ぜる形式と周波数とチャンネルの数が同じなら 8・16・24・32 ビットの整数と 32 ビットの浮動小数点を受ける。違えば S_FALSE で混ぜる形式を
  渡し (Initialize は 0x88890008)、フレームの大きさか一秒のバイト数の合わない形式は E_INVALIDARG。
- 区画のフレームの数は、長さ (100 ナノ秒) × 48000 / 10^7 を近い整数に丸めたものと 1056 の大きい方。長さ 0 から 3 秒まで測った。
- 用意した後の Initialize は 0x88890002 で、その後の GetStreamLatency は 0x88890004 (AUDCLNT_E_DEVICE_INVALIDATED)。
- 装置は 10 ミリ秒の格子の境ごとに 480 フレームを取る。溜まりが無くなっても鳴り続ける (Start は 0x88890005)。
- GetBuffer: 貸したままなら 0x88890007、空きより多ければ 0x88890006、0 フレームは NULL で S_OK。いつも区画の先頭の同じ番地で、前に置いた中身は残る。
- ReleaseBuffer: 貸していなければ、0 フレームは旗に依らず S_OK、他は 0x88890007。貸してあれば、知らない旗 4 は E_INVALIDARG、多すぎれば 0x88890009 で、
  どちらも貸したまま。0 フレームは取り消し。
- Reset: 鳴っていれば 0x88890005、貸したままなら 0x8889000b で、プロセスで初めの 0x8889000b だけ最後のエラーを 0 にする。
- クライアントを先に手放しても、出力の面がある間は流れが生きている。
- 読み込まれる DLL は、列挙する物・Activate・GetMixFormat・Initialize の四つの段で増え、CoUninitialize の後も残る。
- Initialize の旗と長さと知らせのイベントは guest/wasapiflags.golden (CI の Windows Server 2025、3 回同じ)。共有モードの旗は上から順に決まる。
  0x10000 があれば E_INVALIDARG。次に 0x1・0x2・0x400000・0x800000 は 0x88890021。次に 0x8 から 0x8000、0x80000000 の無い 0x08000000、
  0x20000 と 0x01000000 の組は E_INVALIDARG。残りは受ける (0x20000 は取り込みの流れに、0x100000 は区画の大きさを変える流れになる)。
  共有モードの周期はどの値でも受けて、区画の大きさを変えない。長さは 10 秒を越えても受け、区画のバイト数が 32 ビットを越えれば 0x80070216、
  負なら E_INVALIDARG。セッションの GUID は受ける。
- SetEventHandle: NULL は E_INVALIDARG、用意の前は 0x88890001、知らせを使わないクライアントは 0x88890011、無いハンドルは 0x80070006、二度目は 0x8000ffff。
  イベントを渡さずに Start すると 0x88890014。
- イベントは、初めの Start の後、10 ミリ秒の格子の境ごとに立つ (区画が空でも)。Stop の後も 40 回立つ。Start の前は立たない。Reset は変えない。
  アプリがハンドルを閉じても、流れはイベントを持ち続ける。
- AUTOCONVERTPCM の形式は guest/wasapiconvert.golden (CI の Windows Server 2025、3 回同じ)。整数の 8・16・24・32 ビットと 32 ビットの浮動小数点を受ける。
  A-law・µ-law・64 ビットの浮動小数点と、周波数 1・2 と 384000 より上は 0x88890008。12 ビット、16 ビットの浮動小数点、チャンネル 0、周波数 0、欄の食い違いと、
  3 チャンネル以上の WAVEFORMATEX は E_INVALIDARG。WAVEFORMATEXTENSIBLE はチャンネル 32 まで受ける。
- 区画は、長さの間のフレーム (四捨五入) と、周波数と質で決まる最も少ない数 (測った 13 の周波数の表) の大きい方。
- 装置が初めに取るのは 3 周期と余分で、後は 10 ミリ秒の分ずつ。余分は、48000 Hz より低ければ 7 (質が良ければ 33) フレームで切り上げ、高ければ
  3 + 4.5 (質が良ければ 30) × 周波数 / 48000 で切り捨て、48000 Hz では無い。Stop・空・Reset の後は余分を取らない。
- 向き eCapture で終端の無い機械の答え (0x80070490) は guest/wasapinone.golden (CI の Windows Server 2025)。

## timeSetEvent のイベントと timeKillEvent の待ち (guest/mmevent.golden、CI の Windows Server 2025、3 回同じ)

- 旗は TIME_PERIODIC・0x10 (SET)・0x20 (PULSE)・0x40・0x80・0x100 (TIME_KILL_SYNCHRONOUS) だけを受ける。他のビットがあれば 0 を返す。
- 知らせ方は 0xF0 の値で決まる。0 は手続き、0x10 は SetEvent、0x20 は PulseEvent、他 (SET と PULSE の両方、0x40、0x80) は番号を返すが鳴っても何もしない。
- イベントが NULL・無いハンドル・閉じたハンドル・プロセスの疑似ハンドルでも番号を返し、鳴っても何も起こらない。一度だけの時計は鳴ると消える (消すと 97)。
- 手続きを呼んでいる間に消すと 0 を返し、もう一度消すと 97 (一度だけの時計でも)。TIME_KILL_SYNCHRONOUS の時計を別のスレッドから消すと、手続きが戻ってから答える。
  手続きの中から自分を消しても止まらない。

## waveOut の繰り返し再生 (guest/waveloop.golden、CI の Windows Server 2025)

- WHDR_BEGINLOOP のバッファから WHDR_ENDLOOP のバッファまでを dwLoops 回鳴らす (0 と 1 は一回、回数は始まりのバッファのもの)。繰り返しに残りがある間の
  WHDR_BEGINLOOP は見ない。バッファは最後に鳴らし終えたときに返り、dwFlags のビットと dwLoops は変えない。位置は繰り返した分も数える。
- WHDR_BEGINLOOP の無い WHDR_ENDLOOP は見ない。WHDR_ENDLOOP の来ない繰り返しのバッファは返らない (後から送れば戻る)。
- waveOutBreakLoop は、入っている繰り返しを次の終わりで抜ける。装置は終わりの 80 ミリ秒前に戻るかを決めるので、それより後の呼び出しはもう一回鳴る
  (呼ぶ時刻を 5 ミリ秒ずつ変えて 3 回測り、境は 80 から 85 ミリ秒前)。繰り返しに入る前 (一時停止のまま) の呼び出しは何もしない。
- 長さ 0 のバッファだけの dwLoops=0xFFFFFFFF の繰り返しは、再生を始めて 500 ミリ秒の間はそのバッファも直後のバッファも返らない。
  先頭を再生中に二つ目を送る方法では、最初に完了を調べたときに [47.4 秒](https://github.com/a-kaibu/sake/actions/runs/52653694895/job/162945162708)、
  [84.8 秒](https://github.com/a-kaibu/sake/actions/runs/52639591297/job/162898341227) 経過し、先頭が返っていたことがある。
  `empty.endless` では一時停止中に二つとも送り、再開してから計る。観測を始める前に 500 ミリ秒経過したら失敗とする。

## waveOutOpen の知らせ方と指定 (guest/waveopen.golden)

- 知らせ方は `flags & 0x70000` の値で決まる。1 = ウィンドウ、2 = スレッド、3 = 手続き、5 = イベントで、ほかの値 (0・4・6・7) は
  何も知らせず、`dwCallback` に何を渡しても開ける。
- ウィンドウの知らせ方は、`dwCallback` が 0 なら何も知らせない。窓でなければ、ほかのどの確かめ (指定・出力先・装置・形式・
  問い合わせ) より先に MMSYSERR_INVALPARAM を返し、最後のエラーは変えない。IsWindow が true を返す値 (下位 16 ビットだけの窓の
  ハンドルも含む) は受ける。
- スレッドの知らせ方は、WOM_OPEN・DONE・CLOSE の後に毎回 WM_USER (wParam・lParam は 0) を続けて積む。0・無い番号・終わった
  スレッド・メッセージの列を持たない他のスレッドには何も届かず、開くのは成功する。
- イベントの知らせ方は、知らせる時にイベントのハンドルなら立てる。NULL・でたらめな値・ミューテックス・閉じたハンドルでも開ける。
- 指定の 0x200〜0x4000 のビットは MMSYSERR_INVALFLAG (窓の確かめの次、出力先の NULL より前)。WAVE_MAPPED (0x4) は
  WAVE_MAPPER に付けたときだけ MMSYSERR_INVALFLAG。ほかのビットは受ける。

## IAudioClient2 と IAudioClient3 (guest/wasapiclient3.golden、CI の Windows Server 2025)

- QueryInterface は IAudioClient と同じポインタで、参照の数も同じ。IMMDevice::Activate の IID でも作れて、最後のエラーは IAudioClient と同じ。
- IsOffloadCapable は種類 0 から 14 で FALSE。他の種類と NULL の出力先は E_INVALIDARG で値に触れない。GetBufferSizeLimits はいつも 0x88890024 で出力に触れない。
- GetSharedModeEnginePeriod は、混ぜる形式として受ける形式で 4 つとも 480。違う形式は 0x88890008 で 0 を書く。NULL は E_INVALIDARG。
- GetCurrentSharedModeEnginePeriod は用意の前後とも混ぜる形式の写しと 480 を返す。NULL は E_POINTER。
- SetClientProperties は NULL が E_POINTER、用意した後は 0x88890002。次に、大きさ 12 と 16 の他・14 を超える種類・0xF の外の旗は E_INVALIDARG、
  RAW は 0x88890027、オフロードは 0x88890022。12 バイトの形は Options を読まない。
- 性質を据えた後の用意 (Initialize と InitializeSharedAudioStream) は、POST_VOLUME_LOOPBACK が 0x88890021、次に種類 12 から 14 が E_INVALIDARG。
  断ったクライアントは性質を据え直して用意できる。
- InitializeSharedAudioStream は順に、NULL の形式が E_INVALIDARG、EVENTCALLBACK とセッションの旗の他が 0x88890021、用意した後が 0x88890002。
  周期は 0 か 480 で、他は 0x88890020。違う形式は周期 0 なら 0x88890008。区画は 1056 フレーム。
- 用意した後の二度目の用意 (0x88890002) の後は、SetEventHandle が 0x80070002、Start は 0x88890014。

## 音の時計と音量のサービス (guest/wasapiservice.golden、CI の Windows Server 2025)

- GetService の IAudioClock・ISimpleAudioVolume・IAudioStreamVolume は、クライアントごとに生きている間は同じ物で、クライアントの参照を一つ持つ。
  IUnknown は別のポインタ、IAudioClock2 は時計の三つ目のポインタ。プロセスで初めに IAudioClock を尋ねた GetService と、初めに作った
  ISimpleAudioVolume は最後のエラーを 0 にする。
- GetFrequency は流れの形式の一秒のバイト数で、位置はそのバイト数の単位。GetCharacteristics は 1。時刻は QueryPerformanceCounter と同じ 100 ナノ秒。
- 再生の位置は、鳴らし始めてからの時間で周期の間も途切れずに進み (溜まりの減り方とは一致しない)、返したフレームの数で止まる。Stop の後は装置が
  取った所まで進んで止まり、Reset で 0。
- GetDevicePosition は鳴っている間に過ぎた周期の分 (480 の倍数) で、空になっても進み、Stop で止まり、Reset で戻らない。
- ISimpleAudioVolume の音量は 0 から 1 (-0.0 は受ける。NaN と範囲の外は E_INVALIDARG)、SetMute の値はそのまま返る。NULL の出力先は 0x800706f4。
  同じセッションの GUID のクライアントは値を分け合い、クライアントを全て手放しても残る。
- IAudioStreamVolume はチャンネルごと。番号の外と、数の違う SetAllVolumes・GetAllVolumes は E_INVALIDARG、NULL は E_POINTER。SetAllVolumes は
  一つでも範囲の外があれば何も変えない。

## PlaySound と sndPlaySound (guest/playsound.golden、CI の Windows Server 2025)

- 一つのプロセスで鳴る音は一つ。次の音が読めたときに前の音が止まる。読めない名前、空の名前 ""、知らないビットの指定は前の音を止めない。
  NULL の名前は止める。SND_NOSTOP は鳴っていれば何もせず FALSE (NULL の名前でも止めない)。
- 成功の最後のエラーは、winmm が同じ音を覚えているかで変わる。ファイルが無いときは 2。待たない呼び出しは、ファイルが無くても TRUE。
- SND_NODEFAULT で無いファイルは FALSE (2。待つ呼び出しは、音が鳴っている間は 3)、WAVE でないファイルは FALSE (0)。SND_MEMORY の WAVE でないものは最後のエラーを変えず FALSE。
  無い資源は 0x716、SND_ALIAS_ID の知らない番号も 0x716。
- 拡張子の無い名前は、そのままで読めなければ ".wav" を付けて読む。SND_LOOP は SND_ASYNC が無ければ一度だけ鳴らす。
- 音の割り当て (HKCU\AppEvents\Schemes\Apps\<アプリ>\<別名>\.Current) を替えて測った (ゲストには無い。PR 3909 の CI の記録):
  - 別名は指定が無いときと SND_ALIAS で引き、ファイルより先。SND_FILENAME は引かない。大文字と小文字は区別しない。相対の名前は今の
    ディレクトリから。SND_APPLICATION でも .Default の割り当てが使われる。
  - 値が空の別名は、SND_NODEFAULT なら FALSE (0x57)、でなければ既定の音 (.Default) を鳴らす。読めない音は SND_NODEFAULT が無ければ既定の音で TRUE。
  - 既定の音も空か無いとき (サウンドの設定「サウンドなし」): 待つ呼び出しは FALSE (2)、待たない呼び出しは TRUE (2)。鳴っている音は止めない。
- sake のレジストリは HKCU\AppEvents の下を作れないので割り当てが無く、「サウンドなし」と同じに答える。

## midiOut (guest/midiout.golden、CI の Windows Server 2025)

- 装置は「Microsoft GS Wavetable Synth」の一つと MIDI マッパー。一度に開けるのは一つで、装置とマッパーのどちらを開いていても次は
  MMSYSERR_ALLOCATED。
- 手続きの通知は呼んだスレッドで、関数が戻る前に届く (MOM_OPEN・MOM_DONE・MOM_CLOSE)。midiOutLongMsg は戻るときには WHDR_DONE。
- midiOutShortMsg はどの語も 0。準備していないヘッダの midiOutLongMsg は、装置を確かめる前に MIDIERR_UNPREPARED。
- 合成器の音量は左右を持たず下の語が両方になる。マッパーは左右をそのまま覚える。閉じた装置の音量は MMSYSERR_BADDEVICEID、NULL は
  MMSYSERR_NODRIVER。
- 名前の後ろのバイトは Windows では毎回違う (sake は 0)。
- sake は音を合成せず、送られたメッセージを流れごとにホストへ渡す (`Sound::Midi`)。合成はホストの仕事で、音色は合成器の音源によるので
  Windows の合成器と同じにはならない。

## 録音の関数 (waveIn・midiIn)、録音の装置の無い機械 (guest/recording.golden)

- waveInGetNumDevs と midiInGetNumDevs は 0。
- GetDevCaps は大きさ 0 なら (入れ物が NULL でも) 成功し、次に NULL を MMSYSERR_INVALPARAM にする。waveIn の WAVE_MAPPER だけは能力 ("Microsoft Sound Mapper") を答え、A 版は 96 バイトまで、W 版は 80 バイトまでを写す。他の番号と midiIn はどれも MMSYSERR_BADDEVICEID。能力の名前の後ろと wReserved1 は Windows の作業域の残りで毎回違う (sake は 0)。
- waveInOpen は、無い窓か NULL の形式、受けない指定 (0x7E10)、NULL の出力先 (問い合わせでないとき)、WAVE_MAPPER と WAVE_MAPPED の順に拒み、残りは MMSYSERR_BADDEVICEID。midiInOpen は NULL の出力先、受けない指定 (0x3FDA)、無い窓の順で、HMIDIIN に 0 を書くのは装置を確かめるときだけ。
- waveInGetID と midiInGetID は、出力先が NULL なら MMSYSERR_INVALPARAM、他は MMSYSERR_INVALHANDLE。
- ヘッダの関数は、NULL か小さい大きさ (waveIn は 32、midiIn は 28 未満) と、受けない dwFlags (waveIn は 0x1F の外、midiIn は 0x2F の外) を、ハンドルより先に MMSYSERR_INVALPARAM にする。準備していないヘッダの PrepareHeader は、失敗しても dwFlags を 0 にする。列にある印は waveIn が 0x10、midiIn が 0x04。
- 閉じる・始める・止める・戻す関数は MMSYSERR_INVALHANDLE、waveInMessage と midiInMessage は MMSYSERR_BADDEVICEID。

## ミキサーの W 版と mixerGetID (guest/mixerw.golden)

- W 版の行と操作子の名前は 0 で埋める。行の構造体は A 版より 112 バイト大きい。行き先の行を引けないとき、A 版は最後のエラーを ERROR_INVALID_PARAMETER にし、W 版は変えない。
- mixerGetID は、旗の種類の欄 (上の 4 ビット) の外が立っていれば MMSYSERR_INVALFLAG、次に NULL の出力先を MMSYSERR_INVALPARAM にする。失敗は番号に -1 を書く。
- 知らない種類 (録音の MIDI・0x6・0x7・0xC 以上) は MMSYSERR_INVALPARAM。
- WAVE_MAPPER で開いた waveOut は装置 0 のミキサー、MIDI_MAPPER で開いた midiOut と装置の番号 -1 は MMSYSERR_NODRIVER。
