# kernel32 の、Windows 実機で測った規則

実機の出力から決めた規則。英語は CI の Windows (1252、`guest/<名前>.golden`)、日本語は日本語版 Windows (808、ACP 932、`guest/<名前>.ja-golden`)。実装はこの規則に従い、規則を変えるときは測り直す。

## 932 の ASCII でない文字の並べ方の主の重み (guest/sortkey932.c → guest/sortkey932.txt、808 の日本語の Windows、2026-12-21、体験版 f5b8)

- LCMapStringA(LOCALE_USER_DEFAULT, LCMAP_SORTKEY) の一文字ずつのキーの最初の区切り 01 の前 (主の重み) を、ASCII でない 1 バイトの文字と全ての先頭 (0x81-0x9F・0xE0-0xFC)・後 (0x40-0x7E・0x80-0xFC) の組で測った。LCMapStringA が失敗する文字は無く、NORM_IGNORECASE の有無で主の重みは変わらない。主の重みの長さは 0 (ﾞ・ﾟ・゛・゜ など 8 文字)、2、3、4 バイト。全角の英字は半角と同じ主の重み (Ｍ と M)。
- "a" + 文字・文字 + "a"・"ア" + 文字 の主の重みは一文字ずつの主の重みを並べたものと同じ。ただし ｰ (0xB0)・ヽヾゝゞ (0x8152-0x8155)・々 (0x8158)・ー (0x815B)・‐ (0x815C) は前の文字の主の重みを繰り返す (一文字だけなら ffff などの自分の重み)。
- lstrcmpiA の確かめ: "Symbol" と "ＭＳ ゴシック" は greater、"メイリオ"・"游ゴシック"・"ＳＹＭＢＯＬ" は less、"ア" と "ｱ" は greater、"Arial" と "Ａrial" は less。主の重みが同じ組 (後の 3 つ) は後の重み (幅・かなの種類) で決まり、それは測っていない。
- sake は主の重みの列が違う組 (区切り 01 は主の重みのバイトより小さいので、短い方が他方の先頭なら短い方が先) だけを答え、主の重みが同じか、繰り返しの文字で切れた所までで決まらない組は止める。

## CancelIo (guest/netmisc.golden、808、2026-12-22、体験版 35b2)

ファイルなら待っている要求が無くても TRUE で、最後のエラーを
変えない。NULL・INVALID_HANDLE_VALUE・ファイルでないハンドルは FALSE と ERROR_INVALID_HANDLE。

sake のファイルの読み書きは済むまで呼んだスレッドを待たせるので、CancelIo を呼んだスレッドが出して待っている要求は無い。

## CreateHardLinkA・W (guest/hardlink.golden、CI の Windows、2026-12-25)

- 成功は最後のエラーを変えない。名前が在れば (ディレクトリでも、同じ名前でも) ERROR_ALREADY_EXISTS、元が無ければ ERROR_FILE_NOT_FOUND、元がディレクトリなら ERROR_ACCESS_DENIED、途中が無ければ ERROR_PATH_NOT_FOUND、空の名前は ERROR_PATH_NOT_FOUND、`*` は ERROR_INVALID_NAME。
- 足す名前は区切りで終わってもよい。元のファイルの名前が区切りで終われば ERROR_DIRECTORY。
- 同じファイルの違う名前へ MoveFileExA すると、旗が 0 でも成功して元の名前だけが消える。大文字と小文字だけ違う名前へは二つの名前が残る。
- 同じファイルの違う名前へ CopyFileA すると、同じ名前と同じで `bFailIfExists` なら ERROR_FILE_EXISTS、でなければ ERROR_SHARING_VIOLATION。
- 名前の一つへ別のファイルを移すと、その名前だけが新しい中身になる。写すと、他の名前の中身も変わる。

## CreateSymbolicLinkA・W (guest/symlink.golden、CI の Windows、2026-12-26)

特権 (SeCreateSymbolicLinkPrivilege) をトークンから外したプロセスで測った。開発者モードの旗 2 は測っていない (測る機械の開発者モードの状態で答えが変わる)。

- どちらかの名前が NULL なら ERROR_INVALID_PARAMETER。
- 他は ERROR_PRIVILEGE_NOT_HELD。名前が在る・途中が無い・空の名前・`*`・無いドライブ・MAX_PATH を超える名前・知らない旗でも同じで、何も作らない。
- CreateSymbolicLinkA は読めない名前で access violation。CreateSymbolicLinkW は読めない名前でも ERROR_PRIVILEGE_NOT_HELD。
- 片方が NULL なら、もう片方は読まない。

## CreateDirectoryA・W のセキュリティ記述子と根 (secdir.golden、2026-12-20)

- SECURITY_ATTRIBUTES の nLength (0・4・12・100) と bInheritHandle は答えを変えない。lpSecurityDescriptor が NULL か全て 0 の記述子なら作る。
- 途中のディレクトリが無ければ ERROR_PATH_NOT_FOUND (3)、在る名前は ERROR_ALREADY_EXISTS (183)。
- 根 (`C:`・`C:\`) を作る答えは環境で分かれる: 利用者の実機 808 (日本語版、昇格無し) は ERROR_ALREADY_EXISTS (183)、CI の Windows (GitHub の runner) は ERROR_ACCESS_DENIED (5)。sake はゲームを動かす 808 に合わせ、golden には載せない。

## CreateEventW (guest/eventw.golden、CI の Windows、2026-12-22、体験版 9e38)

- 名前が UTF-16 なことの他は CreateEventA と同じ。A 版と W 版の同じ名前は同じイベントで、後から作るときの手動か自動と初めの状態は見ない。
- 新しいイベントは最後のエラーを 0 にする。同じ名前があれば ERROR_ALREADY_EXISTS (183)、mutex の名前なら NULL と ERROR_INVALID_HANDLE (6)。空の名前は名前の無いイベントになる。
- 手動と初めの状態の引数は 0 でなければ真 (2 でも)。

## CreateFileA の FILE_FLAG_WRITE_THROUGH (writethru.golden、808 実機、2026-12-22、体験版 4025)

- 旗の無い開き方と、作成・書き込み・書き直し・切り詰めの答えも残る中身も同じ (FILE_ATTRIBUTE_NORMAL と共でも旗だけでも)。

## DLL を名前で読み込んだ直後の最後のエラー (guest/loadpairs.golden、808、2026-12-22、3 回同じ、体験版 35b2)

一緒に読み込まれる DLL の初期化が残す値で、先に読み込まれている DLL で変わる。もう読み込まれている DLL は変えない。

- 変えない: advapi32・avrt・hid・kernel.appcore・psapi・usp10・version。0: d3d11・d3d9・dinput8・dsound・dxgi・mpr・msacm32・quartz・uxtheme・winmm。
- combase と dinput は 2、comctl32 は 0x7E、gdi32・imm32・user32 は 0x36B7、oleaut32 は 0xCB。
- shcore・shlwapi・winhttp・ws2_32 は 0 で、ucrtbase が先に読み込まれていれば変えない。ddraw は 0 で、dxgi が先なら変えない。
  wtsapi32 は 2 で、combase が先なら変えない。
- ole32 は 0x7E で、oleaut32 が先なら 0。msvfw32 は 0 で、winmm が先なら 0x7E。
- shell32 は 0x7E で、advapi32 が先なら 0x36B7、advapi32 と user32 が先なら変えない。
- gdiplus は 0x36B7 で、user32 が先なら 2、user32 と、combase・dinput・dinput8 のどれかが先なら変えない。
- d3d8 と ksproxy.ax は 0。d3dx9_35 と d3dx9_43 は 0x36B7 で、user32 が先なら変えない。ksuser と msdmo は 2 で、combase が先なら変えない。
  olepro32 は 0xCB で、oleaut32 が先なら 0、oleaut32 と ole32 が先なら変えない。その後に読み込む上の DLL の値は、七つと一緒に読み込まれる DLL から上の規則で
  決まる通り (guest/loaddx.golden、808、2026-12-22、3 回同じ)。
- d2d1 はいつも 0 で、一緒に読み込まれるのは msvcrt だけ。dwrite はいつも 0x7A で、一緒に読み込まれるのは bcryptprimitives・msvcp_win・rpcrt4・ucrtbase (guest/loadd2d.golden、808、2026-12-22、3 回同じ)。
- opengl32 は combase も shell32 も先に無ければ 2 (combase の初期化)、どちらか有って user32 が無ければ 0x36B7 (user32 の初期化)、他は変えない。shell32 だけが有るときは combase が無くても変えない (combase を一緒に読み込まない comctl32 や user32 だけのときは 2)。一緒に読み込まれるのは advapi32・combase・dxcore・gdi32・gdi32full・glu32・imm32・msvcp_win・msvcrt・rpcrt4・sechost・ucrtbase・user32・win32u (guest/loadgl.golden、CI の Windows、2026-12-22)。
- comdlg32 は 0x7E で、comctl32 が先なら 2 (combase の初期化の値)、comctl32 と combase が先なら変えない (guest/loadcdlg.golden と guest/delaymods.golden の dialog、808、2026-12-22、2 回同じ)。 CI の Windows Server 2025 は wintypes も一緒に読み込み、msvfw32 が先なら変えない (guest/windows-2025/loadcdlg.diff)。
- d3dcompiler_47 は、ucrtbase がまだ読み込まれていなければ 0、読み込まれていれば呼ぶ前の値のまま。一緒に読み込まれるのは cryptsp・msvcp_win・rpcrt4・ucrtbase (guest/loadd3dc.golden、CI の Windows Server 2025、2026-12-22、2 回同じ)。
- d3d12 は、先に何が読み込まれていても 0 (自分が既に読み込まれているときだけ、呼ぶ前の値のまま)。一緒に読み込まれるのは msvcp_win・ucrtbase (guest/loadd12set.golden、CI の Windows Server 2025、2026-12-22、2 回同じ)。

## DeleteFileW (guest/namecase.golden、808 と CI の Windows、2026-12-21)

- ANSI にできない名前 (ω・ẞ・補助面など) のファイルも消して TRUE、最後のエラーは変えない。消したものをもう一度消すと FALSE と ERROR_FILE_NOT_FOUND (2)。

## EnumSystemLocalesA と地域の表 (guest/locales.golden・locales.ja-golden)

- 0・LCID_INSTALLED・LCID_SUPPORTED は同じ 259 の地域、LCID_ALTERNATE_SORTS は 14 の地域。番号は 8 桁の小文字の 16 進。
- LCID_INSTALLED | LCID_SUPPORTED と 8 は呼ばずに FALSE と ERROR_INVALID_FLAGS。呼び戻しが FALSE なら止めて TRUE。
  最後のエラーは変えない。英語版 (CI) と日本語版 (808) で同じ順と同じ地域。
- GetLocaleInfoA の英語の名前の A 版はその地域の ANSI コードページのバイトで、既定の ANSI コードページによらない
  (932 でも `C\xf4te d\x92Ivoire`)。地域にコードページが無い (LOCALE_IDEFAULTANSICODEPAGE が 0) Māori は既定の ANSI
  コードページで最も近い文字になる (1252 は `Maori`、932 は `M?ori`)。

## FindFirstChangeNotificationA と、ファイルの操作の起こす変化 (chgnotif.golden・chgkinds.golden、2026-12-21、日本語版 Windows 808)

- 無い名前は ERROR_FILE_NOT_FOUND、ファイルは ERROR_DIRECTORY、フィルタが空か知らないビットは ERROR_INVALID_PARAMETER で INVALID_HANDLE_VALUE。成功は最後のエラーを変えない。FindCloseChangeNotification(INVALID_HANDLE_VALUE) は TRUE。FindClose(INVALID_HANDLE_VALUE) は FALSE と ERROR_INVALID_HANDLE。
- 合図は待っても消えず、FindNextChangeNotification が消す。前の合図の後に変化があれば、消さずに TRUE。待っている要求が複数あれば、変化は一つずつ終える。
- 書き込みは閉じるまで伝わらない (閉じると書いた時刻、伸びていれば大きさ)。0 バイトの書き込みと、書かずに閉じたときは何も起きない。SetEndOfFile は同じ長さでもすぐ書いた時刻の変化になる。
- CREATE_ALWAYS は属性と書いた時刻 (中身があれば大きさも)、TRUNCATE_EXISTING は中身があるときだけ大きさと書いた時刻。
- CopyFileA は、作る (名前と親の書いた時刻) か空にする変化、中身を書く変化、書いた時刻を合わせる変化の順。MoveFileA は同じディレクトリなら名前の変化が一つ (ARCHIVE が新しく付けば属性も)、違うディレクトリなら元と先に一つずつ。
- 名前が増えたディレクトリ自身は、上のディレクトリから見て書いた時刻が変わる。減ったときは伝わらない。
- 見張るディレクトリの名前を変えても見張り続ける。消すと、どのフィルタの通知も合図され、FindNextChangeNotification は ERROR_ACCESS_DENIED で FALSE。
- 触れた時刻 (0x20) と作った時刻 (0x40) の変化は、同じ操作でも実行ごとに変わったので正解データに入れない。sake はこの二つとセキュリティのフィルタを受けない。

## FindFirstFileExA・W と SetFileAttributesW と SleepEx (guest/findex.golden・sleepex.golden、808、2026-12-22、3 回同じ、体験版 35b2 の mono.dll)

- FindFirstFileEx は FindFirstFile と同じ検索。返す面 0 と 1 を受け、2 は ERROR_INVALID_PARAMETER。探し方 1 (FindExSearchLimitToDirectories) と旗 2 (FIND_FIRST_EX_LARGE_FETCH) は答えを変えない (ファイルも返る)。
- WIN32_FIND_DATA の名前と別名は 0 までを書き、欄の残りのバイトには触れない (A も W も)。
- SetFileAttributesW は 0x2020 をそのまま残す。無いファイルは ERROR_FILE_NOT_FOUND。
- SleepEx は積まれた APC が無ければ、警告できる待ちもできない待ちも 0 を返し、最後のエラーを変えない。

## FindResourceW (guest/findresw.golden、808、2026-12-20)

- UTF-16 の名前と種類で、FindResourceA と全く同じ答えと最後のエラーを返す (名前・小文字・番号・"#10" の種類・"#7" の名前・文字列の種類と番号の名前・NULL のモジュール・無い名前 0x716・無い種類 0x715)。見つかれば最後のエラーは変えない。

## FlushInstructionCache (guest/flushic.golden)

- プロセスのハンドル (今のプロセス、NULL、でたらめな値、スレッドの擬似ハンドル) と範囲 (NULL、自分の命令、割り当てていない番地、
  0x80000000、長さ 0xFFFFFFFF) のどの組でも TRUE。最後のエラーは変えない。

## FormatMessageA・FormatMessageW (formatmsg.ja-golden・trialmisc.golden で確定)

- FROM_SYSTEM | IGNORE_INSERTS (0x1200、ARGUMENT_ARRAY 0x2000 を足しても同じ)。言語 0 と 0x400 は画面の言語 (日本語版なら日本語)、0x409 は英語、0x411 は日本語
- 文の終わりは CRLF。返す長さは終わりの 0 を数えない (A 版はバイト、W 版は UTF-16 の単位)。成功は最後のエラーを変えない
- W 版: 入れ物が長さ + 1 単位に足りなければ大きさ - 1 単位までと 0 を書き、0 を返して ERROR_INSUFFICIENT_BUFFER (0x7a)。大きさ 0 は何も書かない
- A 版: 大きさを W 版の単位の数と見て、W 版の長さ以下なら何も書かない (8 バイトの入れ物は 'Z' のまま)。超えれば 932 のバイトへ変え、バイトの長さ + 1 に足りなければ大きさ - 1 バイトまでと 0 を書く (どちらも 0x7a で 0)。測ったのは切る所が CR か LF の場合だけ
- 無い番号 (0xFFFF) は ERROR_MR_MID_NOT_FOUND (0x13d) で 0、入れ物は変えない
- 幅 0xFF (MAX_WIDTH_MASK) は終わりの CRLF を空白一つにする (長さは 1 減る)
- ALLOCATE_BUFFER は同じ文を LocalAlloc のブロックに置いて指し先を書く。LocalFree で NULL が返る
- 英語版 Windows に資源の無い言語 (0x411・0x412・0x804) を渡すと、その言語をプロセスで初めて引いたときは ERROR_MUI_FILE_NOT_FOUND (0x3afc)、二度目からは ERROR_MUI_FILE_NOT_LOADED (0x3b01) で 0。A 版・W 版を問わず、言語ごとに数える (formatlang.golden)

## GetCommandLineW (guest/process.golden)

- いつも同じ指し先で、GetCommandLineA とは別の所。各語は A 版の各バイトと同じ (ASCII のパス)。

## GetFullPathNameA・GetFullPathNameW (guest/fullname.golden・fullpathw.golden、CI の Windows、2026-12-22)

- 名前を開かずに文字だけで畳む。使えない字も、無いドライブもそのまま残る。小文字のドライブの字は大文字になる。
- 頭は `\\サーバー\共有`、`\\?\`・`\\.\`、`X:\`、`\`、`X:`、現在のディレクトリの順に見分け、`..` は頭より上へ行かない。
- 終わりの部分は点と空白を全て落とし (空になれば区切りで終わる)、途中の部分は、前が点でない終わりの点を一つだけ落とす。
- DOS のデバイスの名前は、終わりの点・空白・コロンを除いて比べ、`\\.\` を付けただけの名前になる。ポートの番号は上付きの 1・2・3 でもよい。道筋の最後の部分がデバイスとみなされるのは `NUL` だけ。
- A 版の失敗: NULL・空・空白だけの名前と、つないだ長さが 32766 を超える名前は ERROR_INVALID_NAME、259 を超えれば ERROR_FILENAME_EXCED_RANGE、32767 バイト以上は ERROR_INVALID_PARAMETER。
- 収まらない入れ物には、A 版は何も書かず、W 版は空の名前と NULL の lpFilePart を書く。
- CreateFile の名前も、終わりの部分の点と空白を落とす。途中の部分のコロンは ERROR_INVALID_NAME、NULL の名前は ERROR_PATH_NOT_FOUND (guest/d3dfiles.golden)。

## GetFullPathNameW (guest/fullpathw.golden、808)

- 途中の部分は終わりの点を一つだけ落とし、終わりの部分は点と空白を全て落とす。装置の名前 (`nul`・`con`・`com1`) は `\\.\` の付いた名前で、`NUL.txt` はただのファイルの名前。
- `\\?\` の名前も `.` と `..` を畳む。NULL と空の名前は 0 と ERROR_INVALID_NAME (123)。

## GetModuleFileNameW と InitializeSListHead (guest/process.golden・sysmisc.golden)

- GetModuleFileNameW は A 版と同じ長さ・同じ文字 (ASCII のパス) を単位で書き、切り詰め (size - 1 単位と 0、size と
  ERROR_INSUFFICIENT_BUFFER)・成功で最後のエラー 0・知らない基底の ERROR_MOD_NOT_FOUND も A 版と同じ。
- InitializeSListHead は頭の 8 バイトだけを 0 にする。8 の倍数でない番地も同じ。最後のエラーは変えない。
- GetSystemInfo の wProcessorRevision: 拡張のモデルは元の系列 (拡張の系列を足す前) が 6 か 15 のときに足す
  (AMD の CPUID 0x00A10F11 は系列 0x19、リビジョン 0x1101)。

## GetNativeSystemInfo (guest/nativeinfo.golden、808、2026-12-21、体験版 c02c)

- 64 ビットの Windows の 32 ビットのプロセス (LARGEADDRESSAWARE の無い実行ファイル) から: wProcessorArchitecture 9 (AMD64)、予約 0、頁 0x1000、下限 0x10000、上限 0xFFFEFFFF、dwProcessorType 8664、確保の単位 0x10000。プロセッサーのマスク・数・系列・リビジョンは GetSystemInfo と同じ。最後のエラーは変えない。
- 3 回とも同じ (sha256 DF6D34B6…、441 バイト)。

## GetStringTypeA・LCMapStringA の写し・InterlockedCompareExchange・FindFirstFileW (guest/ctypea.golden・guest/lcmapsize.golden・guest/lcmapshort.golden・guest/lcmapwest.golden・guest/lcmappair.golden・guest/lcmappairshort.golden・guest/cmpxchg.golden・guest/findfilew.golden、CI の Windows と 808、2026-12-21、体験版 9ecf)

- GetStringTypeA と LCMapStringA は、地域 (0x411 は 932、0x409 は 1252、0 は既定) の ANSI コードページで UTF-16 にしてから W の表を引く。932 で変換できない組は U+30FB になる。無い地域 0x7777 は ERROR_INVALID_PARAMETER。種類 0・3 と旗 0・両方の旗は ERROR_INVALID_FLAGS。
- LCMapStringA (LCMAP_LOWERCASE・LCMAP_UPPERCASE) は成功すると、UTF-16 で 128 文字までの列は最後のエラーを変えず、長い列は 0 にする。足りない入れ物は入る文字まで書いて (二バイトの文字は分けない) ERROR_INSUFFICIENT_BUFFER。1252 の ƒ の大文字 U+0191 は 0x83 に戻る。
- InterlockedCompareExchange は 4 の倍数でない番地でも動き、最後のエラーを変えない。
- FindFirstFileW は FindFirstFileA と同じ型紙・順・誤り。WIN32_FIND_DATAW の dwReserved0・dwReserved1 には触れない (A は 0 を書く)。

## GetSystemWow64DirectoryA (guest/wow64dir.golden、CI の Windows Server 2025、2026-12-21、3 回同じ、体験版 c02c)

- 足りる入れ物: `C:\Windows\SysWOW64` を書き、終わりの 0 を除く長さ 0x13。大きさがちょうど 0x14 でも同じ。
- NULL と大きさ 0、大きさ 0、1、0x13: 終わりの 0 を含む長さ 0x14 を返し、入れ物に何も書かない。
- 最後のエラーはどれも変えない。ディレクトリの属性は 0x10。

## GetTempPathA (guest/temppath.golden)

- 環境変数 TMP、無ければ TEMP、無ければ USERPROFILE の値を使い、どれも無ければ Windows のディレクトリ (C:\Windows)。
- 値は完全な名前にし (`c:/SakeTmp/Inner` は `c:\SakeTmp\Inner\`、ドライブの文字の大文字と小文字は保つ)、区切りで終わらなければ `\` を足す。
  存在しないディレクトリでもそのまま返す。
- 入れ物が名前と終わりの 0 を収められなければ、何も書かずに終わりの 0 を含む長さを返す。収まれば名前の長さ。最後のエラーは変えない。
- 空の値の TMP では長さ 1 を返した (中身は測っていない。sake は Unsupported)。

## GetTempPathW (guest/temppathw.golden、808)

- 大きさの全体を書く: 名前と終わりの 0 の後ろも 0 で埋める。
- 変数の値が終わりの 0 と一緒に収まらなければ全体を 0 にし、値に区切りを足して 0 を含めた長さを返す。値は収まるが足した区切りが収まらなければ、区切りの無い名前を書いて 0 を含めた長さを返す。
- 最後のエラーは変えない。

## GetVersionExA の OSVERSIONINFOEXA (guest/versionex.golden、808 Windows 11 Home 10.0.26300、2026-12-21、体験版 c02c)

- 大きさ 156: TRUE、最後のエラーを変えない。版 6.2.9200・platform 2 は OSVERSIONINFOA と同じ (互換の宣言の無い実行ファイル。c02c の trial.tmp の manifest も Vista・7 の supportedOS だけ)。
- szCSDVersion は先頭の 0 の一バイトだけを書き、残り 127 バイトは変えない。
- サービスパック 0.0、wSuiteMask 0x300 (VER_SUITE_SINGLEUSERTS | VER_SUITE_PERSONAL)、wProductType 1 (VER_NT_WORKSTATION)、wReserved 0。156 バイトより後ろは書かない。
- wSuiteMask と wProductType は Windows の版で変わる (Home の値)。sake の既定のホストは 808 の値を見せる。
- 2 回続けて呼んでも同じ。3 回とも同じ (sha256 DEB99BEC…、636 バイト)。
- CI の windows-2025 (Windows Server): wSuiteMask 0x190、wProductType 3 (VER_NT_SERVER)。他の欄は 808 と同じ (guest/windows-2025/versionex.diff)。

## InitializeCriticalSectionEx (guest/critsecex.golden、測った範囲)

- 回る回数の上の 8 ビットのどれかが立てば FALSE と ERROR_INVALID_PARAMETER で、構造に何も書かない
  (InitializeCriticalSectionAndSpinCount は上の 8 ビットを落とすだけ)。
- 旗 0: InitializeCriticalSectionAndSpinCount と同じ欄 (DebugInfo -1、0 の回数は 0x020007D0)。
- CRITICAL_SECTION_NO_DEBUG_INFO (0x01000000): SpinCount に 0x01000000 を足す (0 の回数は 0x030007D0)。
- RTL_CRITICAL_SECTION_FLAG_DYNAMIC_SPIN (0x02000000): 渡した回数を使わず 0x020007D0。
- RTL_CRITICAL_SECTION_FLAG_STATIC_INIT (0x04000000): 構造に何も書かずに TRUE。
- RTL_CRITICAL_SECTION_FLAG_RESOURCE_TYPE (0x08000000): SpinCount に 0x08000000 を足す。
- 旗の上の 3 ビット (0xE0000000) のどれか、または NO_DEBUG_INFO と FORCE_DEBUG_INFO (0x10000000) の両方は FALSE と
  ERROR_INVALID_PARAMETER。下の 24 ビットの旗は無視する。FORCE_DEBUG_INFO は DebugInfo に ntdll の中を指す番地を置く (sake は Unsupported)。

## InterlockedCompareExchange (guest/krkrboot.golden、CI の Windows)

- 前の値が比べる値と同じなら新しい値を書き、いつも前の値を返す。4 の倍数でない番地も同じ。最後のエラーは変えない

## InterlockedExchangeAdd・InterlockedCompareExchange (guest/intercmp.golden、808、2026-12-22、3 回同じ、体験版 35b2)

- 前の値を返し、足し算は 32 ビットで回る。比べる値が違えば書き込みは前の値のまま。最後のエラーは変えない。境をまたぐ番地も通る。
- 読めるが書けない場所と無い場所は、比べる値に依らず書くアクセス違反。

## IsBad 系 (guest/badptr.golden、CI の Windows、2026-12-22)

- どれも最後のエラーを変えない。0 バイトと上限 0 は番地によらず FALSE。
- IsBadCodePtr は読めるかだけを見て、実行できるかは見ない。PAGE_EXECUTE (0x10) のページも読める。
- 見張り (PAGE_GUARD) のページは TRUE を返し、見張りは外れるので二度目は FALSE。

## IsBadWritePtr (guest/shdir.golden、808、2026-12-22、体験版 c02c)

- 大きさ 0 は NULL でもコードのページでも FALSE。NULL、番地の終わりを越える範囲、コードのページ、確定していないページを含む範囲は TRUE。中身も最後のエラーも変えない。

## IsProcessorFeaturePresent (cpufeature.golden)

- 21 (VIRT_FIRMWARE_ENABLED) は実行機で 0 と 1 に分かれ、CPUID の VMX のビットとも揃わない。sake は 808 と同じ 0
- 61 (MOVDIR64B) は CI の実行機で 0 と 1 に分かれた: CPUID の番号 7 の ECX 28

## IsValidCodePage・条件変数・CloseHandle の疑似ハンドル (guest/sysmisc.golden)

- IsValidCodePage: 既定の名前 (CP_ACP 0・CP_OEMCP 1・CP_MACCP 2・CP_THREAD_ACP 3)、1200・1201 (UTF-16)、51932、
  65535、12345 は FALSE。37・437・850・874・932・936・949・950・1250..1258・1361・10000・20127・20932・28591・50220・
  54936・65000・65001 は TRUE。最後のエラーはどれも変えない。
- InitializeConditionVariable は 0 を書く。Wake(All)ConditionVariable は待つものが無ければ何もしない。
- CloseHandle(GetCurrentProcess()・GetCurrentThread()) は TRUE で最後のエラーを変えない。AreFileApisANSI は TRUE。

## IsWow64Process (guest/wow64.golden、808、2026-12-21、体験版 c02c)

- 自分のプロセスの疑似ハンドル (2 回とも)、OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION) で開いた自分のプロセスのハンドル: TRUE、`*wow64` = 1。
- NULL のハンドル: TRUE、`*wow64` = 0 (失敗しない)。
- どれも最後のエラーを変えない (呼ぶ前の 1234 のまま)。
- 子のプロセス・他の権利で開いたハンドル・プロセスでないハンドルは測っていない (sake は `Unsupported`)。
- 3 回とも同じ (sha256 F5A98AAC…、297 バイト)。

## LCMapStringEx (guest/lcmapex.golden)

- en-US・ja-JP・!x-sys-default-locale・空 (不変)・EN-us・NULL の LCMAP_LOWERCASE・LCMAP_UPPERCASE は、全ての単位
  (0000..FFFF) で LCMapStringW(0x411) と同じ写し。知らない形の名前 xx-ZZ も誤りにならず同じ答え。
- 誤りは LCMapStringW と同じ (足りない入れ物は書かずに 0 と ERROR_INSUFFICIENT_BUFFER、長さ 0・NULL の列・NULL の入れ物は
  ERROR_INVALID_PARAMETER、旗 0 は ERROR_INVALID_FLAGS)。成功は最後のエラーを変えない。
- 予約の引数は見ない。大きさの欄が 0 の版の情報 (NLSVERSIONINFO) は書かずに 0 と ERROR_INSUFFICIENT_BUFFER。
  並べ方のハンドル 1 は 0 と ERROR_INVALID_PARAMETER。
- Visual C++ 2015 以後の C 実行時ライブラリは起動で GetUserDefaultLocaleName の名前 (日本語版は ja-JP) と 256 単位で問う。

## LoadLibraryA の完全な名前 (guest/loadfull.golden)

- `C:\Windows\system32\<名前>` (区切りは `\` か `/`、大文字と小文字は問わない) は名前だけのときと同じハンドル。
- 初めて読み込むと GetModuleFileNameA は渡した綴りを返す (名前だけなら `C:\Windows\System32\<名前>`)。
- 最後のエラー: version.dll は初めてでも変えない (名前だけで初めてなら 0 にする)。user32.dll を完全な名前で初めて読み込むと
  ERROR_SXS_KEY_NOT_FOUND (14007)。読み込み済みなら変えない。sfc.dll (guest/loadsfc.golden) と usp10.dll
  (guest/loadusp.golden) も初めてでも変えない。他の DLL の初めての読み込みは測っていない。
- usp10.dll も読み込める。sake の表に無い DLL は、下の一覧にあれば Unsupported で止める (無いとは答えない)。

## MoveFileA・MoveFileExA・CopyFileA (guest/movecopy.golden、808 と CI の Windows、2026-12-21)

- MoveFileA は成功で最後のエラーを変えない。CopyFileA は成功で 0 にする。
- 移す: 先が在れば (ファイルでもディレクトリでも) 183。同じ名前・大文字と小文字だけ違う名前は TRUE。ディレクトリは中ごと移る。
  元を FILE_SHARE_DELETE 無しで開いていれば 32、有りなら移せてハンドルは移った先を指す。ディレクトリの中のファイルを開いていれば
  FILE_SHARE_DELETE でも 5。ディレクトリを自分の下へ移すと 87。
- REPLACE_EXISTING: ファイルを置き換える。ディレクトリでファイルを置き換えることもできる。先がディレクトリなら 5 (元がディレクトリでも)。
  置き換える先を開いていれば FILE_SHARE_DELETE でも 5。COPY_ALLOWED (2)・1|2・WRITE_THROUGH (8)・0x100 は答えを変えない。
- 写す: 在る先は bFailIfExists で 80、でなければ上書き。先がディレクトリなら bFailIfExists でも 5。同じファイル (大文字と小文字だけ違う名前も)
  は FALSE なら 32、TRUE なら 80。元を排他で開いていれば 32 で先は作らない。元を読みだけ共有 (書き手でも) なら写せる。先を読み書き共有で
  開いていれば (書き手でも) 上書きできる。FILE_ATTRIBUTE_TEMPORARY は元から先へ移り、在った先のものも残る。
- 808 の Remote Control から guest を動かすのは auto mode が止めた (2026-12-21)。第二回・第三回は PR の windows ジョブ (windows-2025) の出力。

## OutputDebugStringA (guest/dbgstra.golden・dbgstrb.golden、CI の windows-2025、2026-12-22、masu の移植)

- OutputDebugStringW と同じく、普通の文字列・空の文字列・NULL・4 KiB より長い文字列で戻り、最後のエラーは変わらない。終わりの 0 まで読めない文字列は呼び出し元の連なりのハンドラが 0xC0000005 を見る。
- ベクタ化されたハンドラが見る例外は 0x40010006 の一つだけで、番地は渡した文字列そのもの (写しではない)。NULL は長さ 1 の空の文字列で、番地は NULL でない。続けると答えると続ける時のハンドラが呼ばれて関数が戻る。

## OutputDebugStringW (guest/dbgstrw.golden・dbgstrv.golden、808、2026-12-21、体験版 9e38)

- デバッガの付いていないプロセスでは、普通の文字列・空の文字列・NULL・4 KiB より長い文字列のどれでも最後のエラーを変えずに戻り、FS:[0] の連なりのハンドラは例外を見ない。
- 終わりの 0 まで読めない文字列は、呼び出し元の連なりのハンドラが 0xC0000005 (読み、読めないアドレス) を見る。
- ベクタ化されたハンドラは例外を二つ見る (続けて起きる)。0x4001000A は旗 0・引数 4 つで、終わりの 0 を含む単位の数、渡した文字列の番地、ANSI にしたバイトの数 (終わりの 0 を含む。U+3055 U+3051 と改行は 4 単位で 6)、ANSI の番地。
  0x40010006 は旗 0・引数 2 つで、ANSI のバイトの数と番地。NULL は長さ 1 の空の文字列で、番地は NULL でない。
- 一つ目のハンドラから順に一つ目の例外、続けて二つ目の例外を見る (guest/dbgstrv.golden、CI の windows-2025、2026-12-22)。二つの例外の ANSI の番地は同じ。呼び出し元の FS:[0] の連なりのハンドラは呼ばれない。
  ハンドラの中の最後のエラーは呼ぶ前のまま。続けると答えると続ける時のハンドラが呼ばれて関数が戻り、一つ目に答えれば二つ目は起きない。どの場合も最後のエラーは変わらない。

## PAGE_GUARD (guest/guard.golden、808、2026-12-21)

- VirtualAlloc は PAGE_READONLY・PAGE_READWRITE・PAGE_EXECUTE_READ・PAGE_EXECUTE_READWRITE に PAGE_GUARD を付けて確定でき、MEM_RESERVE だけでも付く。確保の時の権限にも 0x100 が残り、最後のエラーは変えない
- PAGE_NOACCESS|PAGE_GUARD・PAGE_GUARD だけ・PAGE_GUARD|PAGE_NOCACHE は VirtualAlloc も VirtualProtect も ERROR_INVALID_PARAMETER (87)。VirtualProtect の前の権限は 0 を書く。VirtualProtect の前の権限には見張りの 0x100 も入る
- 見張りのページに、下の権限が許す触れ方 (読む・書く・実行) をすると 0x80000001 (STATUS_GUARD_PAGE_VIOLATION)。フラグ 0、引数 2 つ: 触れ方 (0 読む、1 書く、8 実行) とアドレス。例外のアドレスは命令の eip
- 見張りは一度きりでページごと: 触れたページだけ外れ、隣の見張りのページは残る。ハンドラが同じ命令から続けると元の権限で通る
- 下の権限が許さない触れ方 (PAGE_READONLY|PAGE_GUARD への書き込み、見張りの実行できないページの実行) は STATUS_ACCESS_VIOLATION で、見張りは残る (VirtualQuery は 0x102 のまま)
- VirtualQuery の権限は PAGE_GUARD を足した値で、見張りの続くページは一つの並び (2 ページで大きさ 0x2000、権限 0x104)
- API の受け取り先が見張りのページなら、VirtualQuery は 0 を返して最後のエラーは 0x80000001 (例外は配らない)。見張りは外れる

## ResetEvent (guest/resetevent.golden、808、2026-12-21)

- 手動・自動のイベントを非通知にして TRUE。既に非通知でも TRUE。最後のエラーは変えない (SetEvent も同じ)。
- 閉じたハンドルと mutex のハンドルは FALSE と ERROR_INVALID_HANDLE。

## SList (guest/slist.golden、808)

- 頭は 8 バイト: 先頭の項目、深さ (16 ビット)、最後の 16 ビット。入れても取っても最後の 16 ビットは 0 のまま。
- InterlockedPushEntrySList は前の先頭を、InterlockedPopEntrySList は取った項目を、InterlockedFlushSList は前の先頭を返す。取った項目の次の番地は残る。空なら NULL。最後のエラーは変えない。

## SRW ロック・条件変数・一度だけの初期化 (guest/srwlock.golden・oncefatal.golden、CI の Windows (windows-2025)、2026-12-22)

- SRWLOCK の語は、空きが 0、排他が 1、共有が持つ数の 16 倍に 1 を足した値。排他を待つスレッドがある間、新しい共有は (TryAcquire も) 入れない。待つスレッドは並んだ順に入る。
- ReleaseSRWLockExclusive は持ち方を確かめずに 1 を引く (空きは 0xFFFFFFFF、共有 1 つは 0x10)。例外は上がらない。ReleaseSRWLockShared は、空きなら STATUS_RESOURCE_NOT_OWNED (0xC0000264) の続けられない例外、排他の 1 なら 16 を引いて 0xFFFFFFF1。
- SleepConditionVariableCS・SRW は、起こされれば TRUE で最後のエラーは 0、時間切れなら FALSE と ERROR_TIMEOUT。二度入ったクリティカルセクションは一度だけ抜ける。SRW の旗は 0 と 1 だけで、他は錠に触れずに ERROR_INVALID_PARAMETER。WakeConditionVariable は先に眠ったスレッドから起こす。
- INIT_ONCE の語の下の 2 ビットは、0 が始めていない、1 が同期の途中、2 が終えた (残りが文脈)、3 が非同期の途中。InitOnceExecuteOnce の文脈の置き場が NULL なら、関数にも NULL が渡り、語の文脈は 0。関数が失敗すれば待っていたスレッドがやり直す。
- InitOnceExecuteOnce が始められないか終えられないと、プロセスがその番号で終わる: 文脈の下の 2 ビットが立つと 0xC00000F1、語が非同期の途中だと 0xC00000F0、関数が語を途中でなくすと 0xC0000001。ベクタ化された例外のハンドラだけが、続けられない・引数一つ (スタックの中の、語の最後のバイトの番地) の記録を見る。SEH の連なりと処理されない例外のフィルタは呼ばれない。ハンドラが「続ける」を答えると、続ける時のハンドラの後で FALSE が返る。

## SetEndOfFile (guest/setend.golden、808、2026-12-20)

- 長さを今の位置にする: 縮める (10 バイトを位置 4 で 4 に)、同じ長さ、伸ばす (位置 0x20 で 0x20 に、増えたバイトは 0) のどれも TRUE で、位置は動かさず、最後のエラーは変えない。
- GENERIC_READ だけのハンドルは FALSE と ERROR_ACCESS_DENIED (長さも位置も変えない)。閉じたハンドルと無いハンドル (0x1234) は FALSE と ERROR_INVALID_HANDLE。

## SetThreadIdealProcessor (guest/idealproc.golden・idealmove.golden、808、2026-12-21、体験版 113f)

- 前の望みの CPU を返し、最後のエラーを変えない。始めの値は Windows が割り当て、実行ごとに変わる。
- 割り当てのマスクの中の番号だけを覚える。マスクの外・CPU の数以上 64 以下の番号は問うだけ。65 以上は 0xFFFFFFFF と
  ERROR_INVALID_PARAMETER。
- ハンドルを番号より先に調べる: NULL・現在のプロセスの疑似ハンドルは 0xFFFFFFFF と ERROR_INVALID_HANDLE。終わったスレッドも生きているスレッドと同じに答える。
- SetThreadAffinityMask が望みの CPU を外すと、マスクの中の CPU へ移る。初めの 4 つの CPU では、0 からは 2・1・3、1 からは 3・0・2、
  2 からは 1・3・0、3 からは 0・2・1 の順で初めにマスクに入るもの。マスクを広げても戻らない。

## UTF-16 の環境変数・版・現在のディレクトリ・計算機の名前 (guest/wideenv.golden、808、2026-12-21、体験版 35b2 の mono.dll)

- GetEnvironmentVariableW: 収まれば値と終わりの 0 を書いて長さ、収まらなければ先頭に 0 だけを書いて 0 を含めた長さ (GetEnvironmentVariableA は何も書かない)。大きさ 0 は書かない。どれも最後のエラーを変えない。無い変数・`=` を含む名前・空の名前・ANSI で表せない名前は 0 と ERROR_ENVVAR_NOT_FOUND (203)。空の値は 0 を返す。
- GetVersionExW は 276 バイトと 284 バイトの形だけを受け取り、他の大きさは ERROR_INSUFFICIENT_BUFFER (122) で何も書かない。szCSDVersion は先頭の一単位だけを 0 にする。wSuiteMask と wProductType は GetVersionExA と同じく機械で違う (guest/windows-2025/wideenv.diff)。
- GetCurrentDirectoryW は GetCurrentDirectoryA と同じ規則を単位で数える。収まらなければ何も書かない。
- GetComputerNameA・W は成功しても W だけが最後のエラーを ERROR_ENVVAR_NOT_FOUND (203) にする。足りなければ FALSE と ERROR_BUFFER_OVERFLOW (111)、大きさの欄は 0 を含めた長さ。

## UnhandledExceptionFilter (guest/uef.golden、808、2026-12-21、体験版 0b71)

- 置いた関数を渡した EXCEPTION_POINTERS で一度呼び、答えが -1 なら -1、他 (0・1・2・-2) は 1 を返す。例外の番号には依らない。関数が無ければ 1。最後のエラーは変えない。

## VerSetConditionMask・VerifyVersionInfoW (guest/versionmask.golden、808、2026-12-21、体験版 c02c)

- VerSetConditionMask: 種類の印の一番上のビット (0 から 8) の番号 × 3 の場所に、条件の下の 3 ビット (8 は 0、9 は 1) を前の値へ OR で足し、最上位のビット (63) を立てる。下のビットは見ない (0xFF は 7 番の欄だけ)。種類の印 0 は前の値のまま。既にある欄も OR (全部 1 の値は全部 1 のまま)。最後のエラーは変えない。
- VerifyVersionInfoW: 互換の宣言の無い実行ファイルでは 6.2.9200 と比べる (6.2 以下の以上は TRUE、6.2 SP1・6.3・10.0 は FALSE と ERROR_OLD_WIN_VERSION 1150)。major の等しいは 6 だけ、ビルドの以上は 9200 まで、プラットフォームの等しいは 2。成り立てば最後のエラーを変えない。種類の印 0 は FALSE と ERROR_BAD_ARGUMENTS 160。条件の印 0 は比べずに TRUE。dwOSVersionInfoSize 156 (OSVERSIONINFOEXA の大きさ) も受け取る。major・minor・SP major・SP minor の全部の以上 (0x33、c02c の子) と major・minor (0x3)・SP minor だけ (0x10) も、選んだ欄の辞書の順 (6.1 SP9.9 は TRUE、6.2 SP0.1 は FALSE)。

## W 版のディレクトリ (SetCurrentDirectoryW・RemoveDirectoryW、guest/curdirw.golden、808)

- A 版と同じ規則で、日本語の名前のディレクトリへも移れて消せる。SetCurrentDirectoryW の空の名前は ERROR_INVALID_NAME
  (A 版の名前の解決では PATH_NOT_FOUND になる形)。

## WaitForMultipleObjects・スレッドの優先度・SetFilePointerEx (guest/waitmany.golden・guest/seekex.golden、808、2026-12-21、体験版 2199)

- 数は 1 から 64。0 と 65 は WAIT_FAILED・87。閉じたハンドルと NULL は 6。ファイルの写像のハンドルは待てず 5。待てないハンドルが並べば最初のものの誤りになる。
- 一つを待つ形は番号の小さい合図を選んで WAIT_OBJECT_0 + 番号を返し、選んだものだけを消費する。同じハンドルを 2 度並べてもよい。
- 全てを待つ形は揃うまで何も消費しない。揃えば 0 を返して全てを消費する。同じハンドルを 2 度並べれば 87。
- 捨てられたミューテックスは、一つを待つ形では 0x80 + 番号、全てを待つ形では 0x80。所有は移る。既に持つミューテックスは回数が増える。
- 成功と時間切れは最後のエラーを変えない。スレッドのハンドルは終わりで合図される。
- CreateThread の SECURITY_ATTRIBUTES (12, NULL, TRUE) は成功する。
- 優先度: 初めは 0。GetThreadPriority の失敗は 0x7FFFFFFF・6。-15 と 15 と -2 から 2 が入り、他は 87 で変わらない。終わったスレッドも読み書きでき、初めは 0。
- SetFilePointerEx: 64 ビットで動かし、負になる先・桁あふれは 131 (0x83)、知らない起点は 87 (負でも 87)、ファイルでないハンドルは 6。失敗は出力もファイルの位置も変えない。成功は最後のエラーを変えず、出力が NULL でも動く。0xffffffff で終わる位置も成功。

## lstrcmpA (guest/lstrcmpa.golden、808、2026-12-21、体験版 f5b8)

- 答えは測った 20 の ASCII の組の全てで CompareStringA(LOCALE_USER_DEFAULT, 0) の答えから 2 を引いた値と同じ: 小文字は大文字より前 (a < A)、ハイフンとアポストロフィは後ろに回り (a-b > ab)、空白は前 (a b < ab)。
- プロセスで最初の lstrcmpA だけが最後のエラーを 0 にする。NULL は空の列より前、両方 NULL は 0 で、どれも最後のエラーは ERROR_INVALID_PARAMETER。

## lstrcmpW・lstrcmpiW・lstrlenW (guest/cmpw.golden、808 の日本語版 Windows、2026-12-21、体験版 9e38)

- lstrcmpW・lstrcmpiW の順と答えと最後のエラーは、同じ文字の lstrcmpA・lstrcmpiA と全ての組で同じ。NULL の決まりと、プロセスで最初の比べる呼び出しが最後のエラーを 0 にすることも同じ。
- lstrlenW は終わりの 0 がページの終わりを越えて読めなければ 0 を返す。NULL も 0。どちらも最後のエラーを変えない。

## lstrcpyW (guest/lstrw.golden、808、2026-12-21)

- 2 バイトの単位で 0 の単位まで写して書き先を返す。最後のエラーは変えない。
- NULL・読めない読み元・書けない書き先は NULL を返し、そこまでに書いた単位は残る。書き先が 2 バイトに揃わずページを跨ぐ単位は書かない (cpy.odd は 'Z' のまま)。読み元の跨ぐ単位も読まない。

## riched32 の読み込みと一緒に読み込まれる DLL (guest/richedit.golden・richctl.golden、808、2026-12-20)

- LoadLibraryA("riched32.dll") は成功し、最後のエラーを 0 にする。riched20・usp10・msls31・msvcrt なども一緒に読み込まれ、riched20 は名前で読み込むと同じハンドル。msftedit は読み込まれない。
- 他に読み込まれる DLL は実行ファイルの import の組で変わる (kernel32 と user32 だけの実行ファイルと、体験版 206195984562 と同じ advapi32・comctl32・comdlg32・gdi32・shell32・ole32 を import する実行ファイルでは、shlwapi・combase・shcore などの有無が違う)。
- 体験版と同じ import でコモンコントロール版 6 の manifest を付けても同じ出力だった (manifest は要求する特権が無いと昇格を求められる、エラー 740)。
- Windows の更新で 808 の kernel32.dll の export は関数 0x686 個になった (exports.golden を取った時は 0x680)。

## system32 の msdmo・ksuser・ksproxy.ax・olepro32 (guest/loaddmo.golden・guest/exportsdm.golden、808、2026-12-21、体験版 b502)

- どれも名前だけの LoadLibraryA で読め、GetModuleFileNameA は `C:\Windows\SYSTEM32\` に渡した名前の綴りをつないだ道。拡張子を省いた名前は `.dll` を足して探すので `Ksproxy` は ERROR_MOD_NOT_FOUND (在るのは `.ax`)。
- 最後のエラー: Msdmo を初めて (数が 0 から) 読むと 2、Ksproxy.ax は 0、Ksuser と olepro32 は変えない。読み込み済みなら変えない。
- FreeLibrary は、数が 0 になる回だけ Msdmo が最後のエラーを 0、Ksproxy.ax が 6 にする。Ksuser と olepro32 は変えない。CI の Windows (windows-2025) では Ksproxy.ax も 0 で、違いは guest/windows-2025/loaddmo.diff に置く。
- 在る export の GetProcAddress は最後のエラーを変えず、無い名前は NULL と ERROR_PROC_NOT_FOUND。

## x64 の FLS (guest/x64fls.golden)

- 値は 64 ビットで、幅いっぱいの -1 もそのまま入る。番号・最後のエラー・後始末の順は 32 ビットと同じ。
- 後始末の関数に入るスタックは、戻り先を積む前に 16 の倍数。関数が残した最後のエラーは FlsFree の後にも見える。

## x64 のヒープ・錠・スレッド (guest/x64locks.golden)

- ヒープの番地はどの大きさでも 16 の倍数。
- CRITICAL_SECTION は 40 バイト。DebugInfo は 64 ビットの -1、SpinCount は 32 ビットと同じ 0x020007D0 (渡した回数があればその値) で、上の半分は 0。
- SRWLOCK・CONDITION_VARIABLE・INIT_ONCE は 8 バイトの一語で、下のビットの使い方は 32 ビットと同じ。INIT_ONCE は渡した 64 ビットの値の上の半分も返す。
- 新しいスレッドは、RCX に引数を持ち、RSP が 16 の倍数より 8 小さく、x87 の制御語 0x27F、MXCSR 0x1F80 で開始関数に着く。最後のエラーは 0 ではなく 187 (ERROR_SEM_NOT_FOUND)。

## x64 の待つ関数 (guest/x64waits.golden)

- WaitForMultipleObjectsEx のハンドルの並びは 8 バイトずつ。どれか・全て・期限・数の範囲・同じハンドルの二度の答えは 32 ビットと同じ。
- SignalObjectAndWait は、待つハンドルの誤りを立てる前に見る (立てる側のイベントは立たない)。いっぱいのセマフォと持っていないミューテックスは、待たずに WAIT_FAILED。

## x64 のプログラムの入口 (guest/x64call.golden、2026-12-22)

- x64 の最初のスレッドは、RCX が PEB、RDX が入口の番地、RSP が 16 の倍数より 8 小さく、フラグ 0x246、x87 の制御語 0x27F、MXCSR 0x1F80 で入口に着く (guest/x64call.golden の entry.*)。
- TLS のディレクトリの SizeOfZeroFill の分は 0 にならない (Windows Server 2025 の x64。初めの内容の直後の 0x20 バイトが 0 でなかった)。中身は実行ごとに変わるヒープの残りなので、golden には書かない。

## アトム (guest/atoms.golden・atomsw.golden・rawptr.golden、CI の Windows、2026-12-22)

- 名前は UTF-16 の単位で覚え、ASCII の大文字と小文字だけを同じに見る。é と É、а と А (キリル文字)、全角の ａ と Ａ、あ と ア などは別の名前。A 版は既定のコードページで写してから同じ表を使う。
- 読めない名前は、足すのも探すのも例外にならず ERROR_NOACCESS で 0。名前を書く入れ物は、GetAtomNameW だけが ERROR_NOACCESS で 0 になり、他の三つは access violation。
- グローバルの表の API は user32.dll を読み込んでいなければ ERROR_ACCESS_DENIED で 0。プロセスの表の API は要らない。
- GetAtomName は大きさ 1 を ERROR_INSUFFICIENT_BUFFER で断り、入らない名前は切り詰めて成り立つ。GlobalGetAtomNameA は入らなければ切り詰めた名前を書いて ERROR_MORE_DATA で 0、GlobalGetAtomNameW は終わりの 0 無しで大きさの文字まで書いて成り立つ。

## アドレスの全体を辿る VirtualQuery (guest/vwalk.golden、808、2026-12-21、3 回同じ、体験版 35b2 の mono.dll)

- 0 から答えの長さだけ進むと、隙間なく 0x7FFF0000 に着き、そこで ERROR_INVALID_PARAMETER。空きの確保の先頭・確保の時の権限・種類は 0、権限は PAGE_NOACCESS。
- ヒープの塊 (64 バイトも 1 MiB も)・環境の写し (A・W)・TLS の表と変数・TEB・PEB・CreateDIBSection の画素・CreateStreamOnHGlobal の流れは、どれも確保の時の権限も今の権限も PAGE_READWRITE の MEM_PRIVATE。DIB の画素は 64 KiB の境の確保の先頭から始まり、長さはページに切り上げた大きさ。
- 0x7FFE0000 の共有のページは、確保の先頭が自分の 1 ページだけの PAGE_READONLY の MEM_PRIVATE。
- DLL の頭は PAGE_READONLY、関数は PAGE_EXECUTE_READ の MEM_IMAGE で、確保の時の権限は PAGE_EXECUTE_WRITECOPY。
- DYNAMIC_BASE の実行ファイルの再配置で書き換わるデータのページも、書くまで PAGE_WRITECOPY (再配置の無いページと同じ並び)。読んでも変わらず、書いたページだけが PAGE_READWRITE になる。

## イベント・mutex・セマフォ・待機可能タイマの権利と旗と名前 (guest/syncex.golden・timershare.golden、CI の Windows (windows-2025)、2026-12-23)

- 全ての権利は 0x1F0003 で、mutex だけ 0x1F0001。GENERIC_READ は 0x20001、GENERIC_WRITE は 0x20002 (mutex は 0x20000)、GENERIC_EXECUTE は 0x120000、GENERIC_ALL と MAXIMUM_ALLOWED は全て。
- 新しく作るときはどの権利でも作れ、知らないビットは落ちる。在るものを開くか作り直すときは、写した権利が空か、種類の外のビットがあれば 5、監査の権利 (0x01000000) なら 1314。名前を渡して新しく作るときの監査の権利も 1314。
- 待ちは SYNCHRONIZE が無ければ 5。SetEvent・ResetEvent・PulseEvent・ReleaseSemaphore は、種類違いの 6 が変える権利の 5 より先。SetWaitableTimer・CancelWaitableTimer は逆で、2 のビットの権利の無いハンドルには種類によらず 5 を返す (SYNCHRONIZE だけのスレッドとプロセス、読むために開いたファイル)。ReleaseMutex は権利を見ず、持ち主でなければ 288。
- Ex 版の旗は、イベントが 1 (手動) と 2 (初めから合図)、mutex が 1 (持つ)、タイマが 1 (手動) と 2 (高い分解能) で、セマフォには無い。他は 87。
- 名前は `\` で始まれば 161、`Local\` か `Global\` の後が空か `\` なら 123 (`Local\\X` も)、他の `\` があれば 3。印は重ねてよく、`Local\Local\X`・`Local\Global\X`・`Global\Local\X` は作れる。A 版の名前も 260 文字を超えてよい。頭の綴りは大文字と小文字を区別する (`local\X` は 3)。NULL の名前を開くと 87、空の名前を開くと 6。
- 作るときの断る順は、セマフォの数の誤り (87)、名前を渡したときの監査の権利 (1314)、名前の誤り、種類違い (6)、他の権利 (5)。開くときは、名前の誤り、無い (2)、種類違い (6)、監査の権利 (1314)、他の権利 (5)。開けても最後のエラーは変えない。
- PulseEvent は合図してすぐ戻すので、待つスレッドがいなければ何も残らない。
- 別のプロセスが作ったタイマは、作ったプロセスが終わっても、開いたハンドルがあれば一度きりの合図と周期が続く。持ったまま終わったプロセスの mutex の待ちは WAIT_ABANDONED (0x80)。

## コンソールのコードページ (guest/concode.golden・guest/nocon.golden、808、2026-12-22、体験版 35b2)

- 新しいコンソールの入力と出力のコードページは GetOEMCP と同じ (808 は ACP も OEM も 932)。親のコンソールを受け継ぐと、親が chcp した値になる (65001 のシェルから動かすと 65001) ので、golden は CREATE_NO_WINDOW の新しいコンソールで取る。
- GUI のプログラムはコンソールが無く、GetConsoleCP・GetConsoleOutputCP は 0 と ERROR_INVALID_HANDLE。二度目も同じ。
- 三つとも成功は最後のエラーを変えない。

## スレッドの停止とレジスタ (guest/suspend.golden、808、2026-12-22、3 回同じ、体験版 35b2 の mono.dll)

- SuspendThread は前の停止の数を返す。数 127 の次は 0xFFFFFFFF と ERROR_SIGNAL_REFUSED (0x9C)。終わったスレッドは ERROR_ACCESS_DENIED、NULL とイベントの
  ハンドルは ERROR_INVALID_HANDLE。成功は最後のエラーを変えない。自分を止めたスレッドは、再開されてから 0 で返る。
- 待っているスレッドを止めると、待っているイベントを立てても再開するまで終わらない。
- GetThreadContext は旗の部分だけを書き (制御 [0xB4, 0xCC)、整数 [0x9C, 0xB4)、セグメント [0x8C, 0x9C)、x87 [0x1C, 0x8C)、デバッグ [4, 0x1C)、
  拡張 [0xCC, 0x1EC))、旗に 0x10000 を足す。0x10000 の無い旗でも成功する。CONTEXT_XSTATE (0x10040) は FALSE と ERROR_INVALID_PARAMETER。
- まだ動いていないスレッド: EAX が開始関数、EBX が引数、他の汎用レジスタは 0、EFLAGS は 0x202、CS 0x23・SS と DS と ES と GS 0x2B・FS 0x53、EIP はシステムの中。
  開始関数に着いたときの EFLAGS には ZF と PF が立っている (繰り返しの中で止めたスレッドの 0xCD5 のビットが 0x45)。
- API の中で待つスレッドと自分の CONTEXT は、EIP がシステムの中で、ESP が呼んだ所のすぐ下。
- 終わったスレッドは FALSE と ERROR_GEN_FAILURE、NULL とイベントは ERROR_INVALID_HANDLE。

## スレッドの置き場 (guest/pool.golden、CI の Windows (windows-2025)、2026-12-22)

- QueueUserWorkItem・CreateTimerQueueTimer・RegisterWaitForSingleObject はどのフラグの値も受け、成功なら最後のエラーを変えない。関数は呼んだスレッドと別のスレッドで動く。
- 関数が始まるときの最後のエラーは決まらない (新しいスレッドで 0xBB、使い回したスレッドで前の関数の残り)。
- 仕事 20 個が全て止まっていても、残りの仕事のためにスレッドが増えて全てが同時に動く。
- タイマーの関数の二つ目の引数は TRUE。間隔より関数が長ければ重なって動く。WT_EXECUTEINTIMERTHREAD の関数は重ならず、その間も他のタイマーは動く。
- WT_EXECUTEONLYONCE のタイマーも、間隔があれば繰り返す。期限 INFINITE のタイマーは動かず、変えれば動く。
- もう動いた一度きりのタイマーの ChangeTimerQueueTimer は TRUE だが動かない。繰り返しのタイマーを一度きりに変えて、まだ動いていなければ、また変えられる。
- 消す関数は、動いている関数があれば FALSE と 997 (completion のイベントを渡しても、関数の中から自分を消しても)、INVALID_HANDLE_VALUE なら待って TRUE。イベントは動いている関数の終わりに合図される。
- タイマーの NULL は 87、列と待ちの登録の NULL は 6、待つ対象の NULL は 87 (登録の出力先は NULL になる)。DeleteTimerQueueTimer は列の引数が違っても消せる。
- 繰り返しの待ちは、関数が動いている間も次の合図を取り、重なって動く。WT_EXECUTEINWAITTHREAD の関数が止まっていても、他の登録は動く。外した後の合図は対象に残る。

## ソートキー (sortkey.golden、日本語版は 808 の出力)

- 日本語版 (932) は 0x5C (円記号) の第一の重みだけが英語版と違う: 07 9A (英語版 07 41)
- 日本語版の 2 バイトの文字 (sortkeyja.ja-golden、体験版 206195984562 の注釈の行の 31 文字): 漢字は `WW WW 01 01 01 01 00`、
  全角の記号「」、は大文字と小文字の欄に幅の重み 03 (`WW WW 01 01 03 01 01 00`)、かなは余りの重みを持つ
  (`WW WW 01 [05] 01 01 [C4] FF 02 [C4] FF FF 01 00`)。濁音は清音と同じ主の重み (た・ダ = 22 1A) で区別の重み 05
- 列の区別の重みは文字ごとに 02 か 05、終わりの 02 を除く。余りの重みはかなだけを数え「大きさ (小さいかな C4、他 C6、
  終わりの C6 を除く) FF 02 種類 (カタカナ C4、ひらがな E4、終わりの E4 を除く) FF FF」
- NORM_IGNORECASE でも幅の重み 03 は残る (かな・漢字・全角の記号のキーは変わらない)
- 漢字は ASCII の文字より後に並ぶ (選 = CA B7)。体験版の行と命令の名前の lstrcmpiA は 1、逆は -1、CompareStringA は 3

## ドライブの並び (guest/drivestr.golden、体験版 e155)

- GetLogicalDriveStringsA は、それぞれ 0 で終わる根のうち、並びの終わりの 0 まで入るものだけを並べて終わりの 0 を書く (一つも入らなければ何も書かない)。全て書けば終わりの 0 を除いた長さ、他は含めた長さを返し、最後のエラーは変えない (guest/drivestr.golden)。

## ハンドルの複製 (guest/dupself.golden、808)

- 疑似ハンドルの複製は本物のハンドル。受け取り先が NULL で DUPLICATE_CLOSE_SOURCE なら元を閉じるだけで TRUE。
- プロセスのハンドルが無効なら ERROR_INVALID_HANDLE。

## ヒープの詰め直し HeapCompact (guest/heapcompact.golden、808、2026-12-22)

- 答えは一番長い空いた範囲か確定していない残りのバイト数で、0 にならない。最後のエラーは変えない。旗 (1・2・4・8・0x10・0x40000・
  0x80000000) は答えを変えない。ブロックは動かない。
- 値そのものはヒープの見出しと区画の並びで決まり、実行のたびに変わる。大きさを決めたヒープ (初め 0x1000、最大 0x10000) の作ったばかりの
  答えは 0xF000。

## ファイバー (guest/fiber.golden・guest/fiberproc.golden、CI の Windows (windows-2025)、2026-12-22)

- スレッド環境の 0x10 は、一度もファイバーにしていないスレッドで 0x1E00、ファイバーなら記録の番地、ConvertFiberToThread の後は 0。記録の先頭は引数 (GetFiberData)。
- どの関数も成功なら最後のエラーを変えない。もうファイバーなら 1280、ファイバーでなければ 1281、FIBER_FLAG_FLOAT_SWITCH の他のフラグは 87。
- ファイバーごとなのはレジスタ・スタックの範囲・例外の登録・FLS。最後のエラーと TLS はスレッドのもの。作っただけのファイバーは FLS の欄を持たず、FlsGetValue は 87。
- 関数が受け取る引数は作ったときの値で、始める前に記録の先頭を書き換えても変わらない (GetFiberData は書き換えた値)。
- x87 と SSE の制御の値は、フラグの付いたファイバーだけが離れるときに覚え、続けるときに戻す。フラグの無いファイバーは前のファイバーの値のまま続ける。フラグの付いた新しいファイバーは 0x027F と 0x1F80 で始まる。
- スタックの大きさの決め方は CreateThread と同じ。CreateFiber の大きさは確定する分。
- ファイバーの関数が戻るとスレッドは終了コード 0、今のファイバーを DeleteFiber で消すと 1 で終わる。
- DeleteFiber は眠っているファイバーの FLS の後始末を、呼んだスレッドの上で呼ぶ。FlsFree は全てのスレッドとファイバーの値の後始末を、欄を作った順 (最初に FlsSetValue した順) に呼ぶ。
- 途中まで動いたファイバーは別のスレッドで続けられ、FLS は付いて行き TLS は新しいスレッドのもの。
- ファイバーでないスレッドの SwitchToFiber は、スレッド環境の 0x10 の値 + 0xB8 への書き込みのアクセス違反 (戻した後は 0xB8、初めからスレッドなら 0x1EB8)。
- ウィンドウの手続きの途中で切り替えてよく、それぞれの SendMessageA は、先に始めた方が先に終わっても自分の手続きの答えを受け取る。

## ファイルでない番号への ReadFile・WriteFile・SetEndOfFile (guest/filepseudo.golden、CI の Windows、2026-12-22、体験版 2037)

- 疑似ハンドル (現在のプロセスの 0xFFFFFFFF・現在のスレッドの 0xFFFFFFFE) と NULL は、どれも FALSE で ERROR_INVALID_HANDLE。
- ReadFile と WriteFile は、大きさが 0 でもバッファが NULL でも同じ答えで、数えた大きさへ 0 を書き、バッファには触れない。

## ファイルの時刻と番号 (guest/filetimes.golden・fileinfo.golden・attrex.golden、808)

- 消すか移して空いた名前を 15 秒の中に作り直すと、作った時刻を引き継ぐ (番号は新しい)。ディレクトリも別に引き継ぐ。時刻を比べる計測を 15 秒の中に
  もう一度走らせると答えが変わる。
- 書いた時刻は WriteFile (0 バイトを除く)・CREATE_ALWAYS・長さを変える SetEndOfFile で動く。空のファイルの TRUNCATE_EXISTING は動かさない。
- CopyFile の先は元の書いた時刻を持ち、在った先なら作った時刻と番号を保つ。MoveFileEx の置き換えは移した方の番号。
- 中の名前を作る・消す・移すと、親のディレクトリの書いた時刻が動く。
- SetFilePointerEx の失敗は位置を動かさず、位置は 2^63 - 1 まで。
- CI の Windows (windows-2025) の作業のドライブは、空いた名前の作った時刻を引き継がない (guest/windows-2025/filetimes.diff)。作り直しは今の時刻、移したファイルは元の作った時刻になる。sake は 808 と同じく引き継ぐ。
- 2^63 - 1 の位置からの 1 バイトの ReadFile は 0 バイト読めて成功するが、Windows の上の sake の実ホストでは同じ位置からの std の `read_to_end` が失敗した (CI の windows のジョブ、2026-12-21)。sake の実ホストは終わり以後の読みをホストへ頼まない。

## ファイルの時刻の比べ方・地方時の変換・ディスクの空き・属性 (guest/fileattr.golden、CI の Windows (windows-2025)、2026-12-21)

- CompareFileTime は 64 ビットの符号なしで比べて -1・0・1。LocalFileTimeToFileTime は地方時にずれを足して TRUE (同じ入れ物でもよい)。
  どちらも最後のエラーを変えない。
- GetDiskFreeSpaceA・ExA は成功で最後のエラーを変えない。NULL・`\`・`C:`・`C:\`・`c:\`・`C:/`・`\\?\C:\`・在るディレクトリ (相対でも、
  区切りで終わらなくても) は答える。出し先は NULL でもよい。A のクラスタの数は 2 GiB で丸めない (Ex の全体 = クラスタ × クラスタの大きさ)。
  無いドライブ 3/3、無いディレクトリ A 2 / Ex 3、途中が無ければ 3/3、ファイル 0x10b、空の名前 3。
- SetFileAttributesA は成功で最後のエラーを変えない。ファイルに残る立つ所は 1・2・4・0x20・0x100・0x1000・0x2000・0x20000・0x80000・0x100000
  で、他 (0x10・0x80・0x800・知らないもの) は捨てる。何も残らなければ GetFileAttributesA は 0x80、0x80 と他を渡せば他だけ。ディレクトリも同じで
  0x10 を持ち、0x100 を含めば 87。区切りで終わるファイルの名前は 0x10b (GetFileAttributesA も)。開いているファイルにも変えられ、ハンドルは書ける。
- 作る: 新しいファイルは渡した 1・2・4・0x100・0x1000 と 0x20 を持つ (0x2000 は残らない)。CREATE_ALWAYS で在るファイルを開くと前の属性に足す
  (183)。隠しかシステムのファイルをその属性を渡さずに CREATE_ALWAYS で開けば 5。TRUNCATE_EXISTING と SetEndOfFile はすぐ 0x20 を足し、
  WriteFile は閉じたときに足す (書いた直後はまだ)。開くだけ・OPEN_ALWAYS・OPEN_EXISTING は変えない。
- 読み取り専用: 書く・CREATE_ALWAYS・TRUNCATE_EXISTING・OPEN_ALWAYS で書くのは 5、読むのはよい。DeleteFileA 5 (隠し・システムは消せる)。
  MoveFileA は移せて 0x20 が足る。MoveFileExA の置き換え先なら 5 (隠しは置き換えられる)。CopyFileA の先なら 5、隠し・システムの先も 5、
  bFailIfExists なら 80。写した先は元の属性・0x20・在った先の属性の和。読み取り専用のディレクトリは中を作る・消す・名前を変えるのはよく、
  RemoveDirectoryA は 5。印のあるディレクトリの検索の `.` はそのディレクトリの属性。
- FILE_ATTRIBUTE_ENCRYPTED (0x4000) で作ると CI の Windows では暗号化され 0x4020 になる。sake は暗号化を扱わない (CreateFileA の測っていない属性)。

## ファイルの範囲の錠と FlushFileBuffers (filelock.golden、808 実機 (NTFS)、2026-12-22、体験版 4025)

- LockFile・UnlockFile は成功しても最後のエラーを変えない。錠はハンドルごとで、掛けたハンドル自身が重ねて掛けても ERROR_LOCK_VIOLATION (33)。
- 範囲がぶつかるのは、互いの始まりが相手の終わりより前のとき。長さ 0 の錠も掛かり、位置が相手の範囲の内側 (始まりと終わりを除く) にある
  ときだけぶつかる。同じ位置の長さ 0 の錠は二つ掛かる。
- 範囲は 64 ビットの終わりまで掛けられ、最後のバイトの位置があふれれば ERROR_INVALID_LOCK_RANGE (307)。ハンドルを先に確かめる。
- UnlockFile は同じハンドルのちょうど同じ範囲だけを一つ外し、無ければ ERROR_NOT_LOCKED (158)。
- 他のハンドルの ReadFile・WriteFile は、錠とぶつかれば 33 で、転送量は 0、位置は動かない。長さ 0 の読み書きは通る。ファイルの終わりより
  後ろの錠も同じで、読む長さは終わりで切らずに比べる。
- 触れないバッファ: ReadFile は錠より先に ERROR_NOACCESS (998)。WriteFile は錠が先で、錠が無ければ ERROR_INVALID_USER_BUFFER (1784)。
- 読むだけ・書くだけのハンドルでも掛けられる。NULL・INVALID_HANDLE_VALUE・イベントは ERROR_INVALID_HANDLE。
  読みも書きも求めないハンドル (アクセス 0) は ERROR_ACCESS_DENIED (あふれる範囲でも)。
- SetEndOfFile と CREATE_ALWAYS の切り詰めは錠に拒まれず、錠は残る。ハンドルを閉じると錠は消える。
- CopyFileA は、写す範囲 (元の長さまで) に元か先の錠があれば 33 で、写し先は残らない。在った写し先も消える。終わりより後ろの錠は関係ない。
  写し先を開いたままなら、FILE_SHARE_DELETE の無い開き方では長さだけ元と同じになって残り、FILE_SHARE_DELETE なら名前が消える
  (残った中身は測っていないので、sake はここで止める)。
- FlushFileBuffers は書けるハンドルなら TRUE で最後のエラーを変えない。読むだけのハンドルは ERROR_ACCESS_DENIED、ファイルでないものは 6。

## ファイルを名前で探す・長い名前と短い名前・一時ファイルの W 版 (guest/searchpath.golden・tmpname.golden、CI の Windows、2026-12-22)

- 所を書いていない名前は、中にディレクトリを含んでも並びを順に探す。`C:ab` と DOS のデバイスの名前は見つからない。並びの中の空の所は
  現在のディレクトリ、空の並びはどこも探さない。拡張子は最後の部分に点が無いときだけ足す。
- 答えは所と書いた名前の綴りのまま。足りない入れ物に W 版は空の名前を書き、A 版は触らない。
- GetLongPathName は 8.3 の形をした部分だけを記憶域の綴りに直し、GetShortPathName は書いた名前のまま答える (別名を作らないディスク)。
- GetTempFileNameW は無いディレクトリでも渡した名前を入れ物に書く。書くのは接頭辞を読むより先。

## プロセスとスレッドの番号・設定・優先度の種類・CPU 時間 (guest/procthr.golden・cputime.golden、CI の Windows、2026-12-22)

- 番号を問うには PROCESS_QUERY_INFORMATION か PROCESS_QUERY_LIMITED_INFORMATION (スレッドも同じ形の二つ) のどちらかが要る。
  OpenThread の開いたハンドルは求めた権利だけを持つ。終わったスレッドも、ハンドルが残る間は番号から開ける。
- エラーモードの SEM_NOALIGNMENTFAULTEXCEPT (4) は一度立てると降りない。スレッドのエラーモードは 0x8003 の外のビットで 87。
- 優先度の種類のビットを二つ以上渡せば最も低い種類になる。種類の確かめはハンドルの確かめより先。背景の処理の旗は単独のときだけ効き、
  始めれば種類は NORMAL。
- CPU の時間は時計の割り込みの間隔 (156,250) の倍数。

## プロセスの一覧の写し (guest/toolhelp.golden、808、2026-12-21、体験版 0b71)

- CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS) は最後のエラーを変えない。プロセスの番号の引数は見ず、TH32CS_INHERIT を足しても答えは同じ。写しは作ったときのままで、後で作った (止めたままの) スレッドは新しい写しにだけ数える。
- 最初は番号 0 の "[System Process]" (親 0、優先度 0)、次は番号 4 の "System" (親 0、優先度 8)。普通の優先度の自分は 8 (CI の windows-2025 は低めの優先度で動くので 6)。
- Process32First・Process32Next は成功して最後のエラーを変えない。dwSize と、szExeFile の終わりの 0 の後は書かない。まだ読んでいない写しの Process32Next は最初の項目。写しごとに位置を持つ。
- 終わりは FALSE と ERROR_NO_MORE_FILES (18)。dwSize が 296 より小さければ ERROR_BAD_LENGTH (24) で位置は進まない。大きければ成功。NULL・INVALID_HANDLE_VALUE・閉じた写し・イベントは ERROR_INVALID_HANDLE。
- WaitForSingleObject は WAIT_FAILED と ERROR_ACCESS_DENIED。CloseHandle は TRUE、二度目は ERROR_INVALID_HANDLE。
- 失敗した Process32Next の後の項目の中身は、実行ごとに変わる (スタックの残り) ので golden に入れていない。

## ベクタ化された例外のハンドラ (guest/vectored.golden、CI の Windows (windows-2025)、2026-12-21)

- AddVectoredExceptionHandler・AddVectoredContinueHandler は first が 0 なら末尾、他のどの値でも先頭へ足す。同じ関数も足した数だけ呼ぶ。
  足す・外すはどれも最後のエラーを変えない。外した番号・NULL・もう一方の一覧の番号を外すのは FALSE。
- 例外のハンドラは FS:[0] の連なりより先に呼び、呼ぶ間 FS:[0] は変わらない。-1 だけが続ける答えで、残りの例外のハンドラと連なりを飛ばす。
  他の値 (-2・0x80000000・1・2 も) は次へ進む。続けられない例外でも -1 なら続く (0xC0000025 は上がらない)。
- 続ける時のハンドラは、例外のハンドラ・連なりのハンドラ・未処理の例外の関数のどれが続けると答えても、続ける前に呼ぶ。-1 なら残りを呼ばない。
  連なりのハンドラが RtlUnwind で抜け出せば呼ばない。書き換えた CONTEXT は続けた所に効く。
- 呼ばれている間に自分や他を外せて、外したものは呼ばれない。後ろに足したものは同じ例外で呼ばれ、先頭に足したものは次の例外から呼ばれる。
- ハンドラの中の例外は、入れ子の印も前の記録も無い新しい例外として先頭のハンドラから配る。

## ボリュームとディレクトリの名前の W 版 (guest/volinfo.golden、CI の Windows、2026-12-22)

- W 版の大きさと長さは UTF-16 の単位。GetVolumeInformationW はファイルシステムの名前が入らないときもラベルは書く。
- GetDriveType は区切りで終わる在るディレクトリを 3 とし、最後のエラーを ERROR_NOT_A_REPARSE_POINT にする。終わらなければ 1。

## メモリの量と CPU の並び (guest/machinfo.golden、808、2026-12-21、3 回同じ、体験版 35b2)

- GlobalMemoryStatusEx: 長さの欄が 64 でなければ FALSE と ERROR_INVALID_PARAMETER で何も書かない。成功は最後のエラーを変えない。
  物理と頁ファイルの量はページの倍数、頁ファイルの全体は物理の全体以上、仮想の全体は 0x7FFE0000、仮想の空きは GlobalMemoryStatus と同じ、拡張の空きは 0。
- GetLogicalProcessorInformation: 項目は 24 バイト、最初はコア。コア・節・キャッシュ・パッケージだけが並び、使わない欄は 0。コアのマスクの和は
  GetSystemInfo のマスク。NULL と 0・一バイト足りない大きさは FALSE と ERROR_INSUFFICIENT_BUFFER で要る大きさだけを書く。大きさの所が NULL なら
  ERROR_INVALID_PARAMETER。
- 量と並びそのものは機械で違うので、欄の関係だけを golden にした。sake の機械は物理 8 GiB・頁ファイル 10 GiB・四つのコア。

## ローダの錠 (guest/loaderlock.golden)

- 他のスレッドの DllMain の途中でも、GetModuleHandleA・GetModuleFileNameA・GetProcAddress・読み込んである OS の DLL の LoadLibraryA と
  FreeLibrary は待たない。
- ゲストの DLL の読み込み (読み込み済みで数を増やすだけでも、無いファイルでも)、新しいスレッドの開始関数、スレッドの終わりは、錠が空くまで待つ。
  終わるスレッドの FLS の後始末の関数は、錠を待たずに先に呼ばれる (held.fls_cleaned が 0)。

## 他のプロセスのメモリと、留めたページ・実行だけのページ (guest/othermem.golden・pagemarks.golden、CI の Windows、2026-12-22)

- 写しは 0xE000 バイトずつ。写し元のどこかが読めないまとまりは何も写さず、写す先に書けない所があればそこまで写す。途中で止まれば 299。
- 0x200 バイト以上のまとまりは前から直に写すので、写し元の少し後ろに重なる写す先には、写したばかりのバイトがまた写る。読む順と書く順は
  16 バイトの塊で決まる: 写す先を 16 バイトの境に揃え、残りが 64 バイト以上なら次の 4 塊を読んでから、控えていた 1 塊と読んだ始めの
  3 塊を書いて 4 塊目を控える。残りが 16 バイト以上なら控えを書いてから次の 1 塊を読む。端数は終わりの 16 バイトをまとめて写し、控えは最後に書く。
  0x200 バイトより短いまとまりは全て読んでから書く (pagemarks.golden の overlap・smear)。
- PAGE_EXECUTE のページは PAGE_EXECUTE_READ と同じに読めて走り、VirtualQuery の答えだけが違う。
- 留めたページは VirtualUnlock の答えにだけ現れる。留められる数を超えれば 1453。

## 位置を渡す読み書き (guest/asyncio.golden、CI の Windows (windows-2025)、2026-12-22)

- 転送量の書き先を 0、Internal を STATUS_PENDING にしてから確かめる。読み込みはハンドル (6)、向き (5)、受け取り先 (998、イベントは触らない)、
  hEvent (6)、イベントを下ろす、位置 (87)、ファイルの合図を下ろす、錠の順。書き込みは受け取り先の代わりに、錠 (33) の後で中身を読む (1784)。
  始まる前の失敗は Internal が STATUS_PENDING のまま残り、済んだことを知らせない。
- FILE_FLAG_OVERLAPPED のファイルの読み込みは、中身が記憶にあっても、終わりでも、長さ 0 でも、錠とぶつかっても FALSE と 997 で、欄とイベントは戻る時に済んでいる。書き込みは TRUE で転送量も入る。
- FILE_FLAG_OVERLAPPED でないファイルは結果で答える。終わりからの読み込みは FALSE と 38 (OVERLAPPED の無い読み込みは TRUE と 0 バイト)。位置は 1 バイトでも読み書きすれば範囲の終わりへ、錠に拒まれた読み込みは始まりへ動く。
- 位置の -1 は書き込みならファイルの終わり、-2 は FILE_FLAG_OVERLAPPED でないファイルの今の位置。他の負は 87。
- FILE_FLAG_OVERLAPPED のファイルの合図は開いた時に立っていて、始まる時に下り、hEvent が無く FILE_SKIP_SET_EVENT_ON_HANDLE も無ければ済んだ時に立つ。
- SetFileCompletionNotificationModes で消した知らせは、0 を渡しても戻らない。
- GetOverlappedResult は済んでいればハンドルを見ない。成功は最後のエラーを 0 にする。合図が立って Internal が STATUS_PENDING のままなら TRUE と 997。

## 体験版 47d8 の UCRT とセクション (secmany・modex・crtthread・valloctop.golden、808、2026-12-21)

- クリティカルセクションで待つと SpinCount は DYNAMIC_SPIN の印があるときだけ一つ減る (固定の 4000 と 1 はそのまま)。NO_DEBUG_INFO の
  印のセクションは DebugInfo が -1 のままで記録が付かない。LockSemaphore はどちらも -1 になる。
- GetModuleHandleExW: 旗 0・1・2 は名前 (NULL は実行ファイル)、4・5・6 はアドレス。3・7・8 と、4・5・6 で NULL のアドレスは 87。無ければ 126
  (空の名前も)。失敗は出力先に NULL を書く。旗 0 は読み込んだ数を増やし (FreeLibrary が二度要る)、旗 2 は増やさない。成功は最後のエラーを
  変えない。
- PEB の ProcessParameters は NULL でなく、Flags は NORMALIZED (1) が立ち一番上のビットは立たない。Length は 0 でなく MaximumLength 以下、
  StandardOutput は GetStdHandle(STD_OUTPUT_HANDLE) と同じ。sake は構造の長さ・印・標準のハンドルを書き、他の欄は 0。
- kernel.appcore の AppPolicyGetThreadInitializationType と AppPolicyGetProcessTerminationMethod は -4 と -6 で 0 を書いて 0、-5 で 0 を書いて
  0xD000007C、NULL は書かずに 87。最後のエラーは変えない。
- FreeLibraryAndExitThread は NULL でもスレッドを code で終える。読み込んだ数は一つ減る。
- MEM_TOP_DOWN: 最も高い空き (前の上からの確保のすぐ下) に置く。MEM_COMMIT だけでも予約して確定する。放した後の同じ大きさの確保は同じ
  番地。番地を渡せば効かない。MEM_TOP_DOWN だけは 87。

## 作成のフラグとスタックの大きさ CreateThread (guest/threadflags.golden・guest/threadstack.golden、808、2026-12-22、体験版 7766)

- 作成のフラグは 32 ビットのどれを立ててもスレッドができ、最後のエラーを変えない。止まって始まるのは 4 を含むときだけ (体験版 7766 は _beginthreadex に 1 を渡す)。
- スタックの予約と確定: STACK_SIZE_PARAM_IS_A_RESERVATION (0x10000) があれば引数は予約で、確定は実行ファイルのヘッダの SizeOfStackCommit。無ければ引数は確定で、予約はヘッダの SizeOfStackReserve。0 はどちらもヘッダの値。
- 確定が予約に届けば (等しいときも)、予約は確定を 1 MiB の倍数へ切り上げたもの。届かなければ予約を 64 KiB の倍数へ切り上げたもの。だから 0x10000 を付けて小さい大きさを頼むと、ヘッダの予約が 0x180000 でも 1 MiB になる。
- 切り上げた大きさが 0x7FFE0000 までは、場所が無ければ ERROR_NOT_ENOUGH_MEMORY、0x7FFF0000 は ERROR_INVALID_ADDRESS (0x1E7)、それより大きければ ERROR_INVALID_PARAMETER。

## 例外のハンドラが呼ばれたときのレジスタとスタック (guest/sehframe.golden、808 と CI の Windows、2026-12-21、体験版 9ecf)

- ESP から戻り先と四つの引数 (記録・登録・CONTEXT・配送の登録) が並ぶ。EBP は入れ子の登録の 12 バイト上の枠を指し、[EBP] に保った EBP、[EBP+4] に戻り先、
  [EBP+8] から同じ四つの引数、[EBP+0x18] にハンドラがある。枠を作らずに EBP から引数を読むハンドラ (Borland のランタイム) が動く。
- EBP - ESP は 0x20。ECX はハンドラ、EDX は入れ子の登録のハンドラ、EAX・EBX・ESI・EDI は 0、方向のフラグは消えている。
- 保った EBP は、配送なら CONTEXT より下、巻き戻しなら CONTEXT より上の番地。

## 個別の権利で開くファイル (filegeneric)

- FILE_GENERIC_READ と FILE_GENERIC_WRITE の個別の権利で開いたハンドルは、GENERIC_READ と GENERIC_WRITE と同じに読み書きでき、共有の衝突も同じ。

## 写像 (CreateFileMappingA・MapViewOfFile)

guest/filemap.golden・guest/filemap2.golden (808、3 回同じ)。

- CreateFileMappingA のページファイル (INVALID_HANDLE_VALUE か NULL) の写像: PAGE_READONLY・READWRITE・WRITECOPY・EXECUTE_READ・EXECUTE_READWRITE に SEC_COMMIT か SEC_RESERVE を組める。PAGE_NOACCESS・0・大きさ 0・SEC_RESERVE|SEC_COMMIT・SEC_NOCACHE・PAGE_GUARD は 87、SEC_IMAGE は 193。成功は最後のエラー 0。同じ名前は大きさと保護を見ずに同じ写像で 183、イベントの名前は 6。大きさの上の語 1 (4 GiB 以上) も成功する (sake は扱わない)。
- OpenFileMappingA: 成功は最後のエラーを変えない。NULL の名前 87、無い名前 2、イベントの名前 6。FILE_MAP_READ・FILE_MAP_COPY で開いたハンドルは書く見え方が 5 で、読む見え方と書くまで共有の見え方は置ける。
- 名前は最後のハンドルで消える (見え方が残っても OpenFileMappingA は 2、同じ名前の CreateFileMappingA は新しい写像で 0)。写像のハンドルの WaitForSingleObject は WAIT_FAILED と 5。二度目の CloseHandle は 6。
- MapViewOfFile: 成功は最後のエラーを変えず、先頭は 64 KiB に揃う。VirtualQuery は MEM_MAPPED、AllocationProtect は見え方の権限 (アクセス 0 は 1、WRITE・ALL・READ|WRITE・COPY|WRITE は 4、READ・COPY|READ は 2、COPY は 8、READ|EXECUTE は 0x20、WRITE|EXECUTE は 0x40、COPY|EXECUTE は 0x80)。長さはページへ切り上げ、0 は終わりまで。位置が 64 KiB の倍数でなければ 1132、写像を越える位置か範囲は 5、NULL のハンドルは 6。読むだけ・書くまで共有・EXECUTE_READ の写像への WRITE と、実行できない写像への EXECUTE は 5。
- FILE_MAP_COPY の見え方は書くまで共有し、書いたページだけが PAGE_READWRITE の自分のものになる (以後は他の見え方の書き込みが見えない)。読み書きの見え方のページを VirtualProtect で PAGE_WRITECOPY にすると 8 で、書くとそのページだけが写って 4 になる。写したページへの PAGE_WRITECOPY は 4 のまま。
- 見え方への VirtualProtect: PAGE_READONLY・PAGE_WRITECOPY は成功、実行できない写像への PAGE_EXECUTE_READWRITE と書くまで共有のまだ写していないページへの PAGE_READWRITE は 87 で、受け取り先は 1。見え方の先頭の VirtualFree(MEM_RELEASE) と SEC_RESERVE の見え方の MEM_DECOMMIT は 87。
- UnmapViewOfFile は見え方の途中のアドレスでも全てを外し、成功は最後のエラーを変えない。二度目・NULL・VirtualAlloc の領域は 487。写像のハンドルを閉じても見え方は残る。MapViewOfFileEx は空いた 64 KiB の境なら置き、使用中 (VirtualAlloc の予約の中も) は 487、揃っていなければ 1132。
- SEC_RESERVE の見え方のページは MEM_RESERVE で、書くと例外。見え方の中の VirtualAlloc(MEM_COMMIT) はそのページを写像で確定し、確定した見え方は求めた権限 (読み書きの見え方は PAGE_READONLY・PAGE_READWRITE、書くまで共有の見え方は PAGE_WRITECOPY で、PAGE_READWRITE は 87)、他の見え方はそれぞれの見え方の権限で見せる。確定済みのページは求めた権限になる。見え方を越える範囲と MEM_RESERVE は 487。

### 名前の付いた写像を二つのプロセスで使う (guest/sharemap.golden、CI の Windows (windows-2025)、2026-12-22)

- 親が書いた値は子に、子が書いた値は親に見える。書くまで共有の見え方は、写す前は他のプロセスの書いた値を見せ、写した後は自分の値だけを見せる。
- SEC_RESERVE の写像で一つのプロセスが確定したページは、他のプロセスの見え方でも MEM_COMMIT・PAGE_READWRITE になり、値も見える。確定したプロセスが終わっても確定したまま。
- 写像は、どれかのプロセスにハンドルか見え方が残る間は生きる。ハンドルを閉じ忘れて終わったプロセスの分は終わりで消える: そのプロセスだけが持っていた写像は、終わった後の OpenFileMappingA で 2。
- 名前は最後のハンドルで消える。見え方だけが残る写像は、値は読めても OpenFileMappingA は 2。
- FILE_MAP_WRITE で開いたハンドルは読み書きの見え方だけを許し、読む見え方と書くまで共有の見え方は 5。FILE_MAP_READ | FILE_MAP_WRITE のハンドルは三つとも許す。

### ファイルを裏にする、読むだけと書くまで共有の写像 (guest/filemapro.golden、CI の Windows (windows-2025)、2026-12-21)

- 大きさ 0 はファイル全体。空のファイルの全体は 1006、ファイルより大きい大きさ (4 GiB 以上も) は 8。成功は最後のエラー 0。
- 権利: 書くだけのハンドルは 5。読むハンドルの PAGE_READWRITE と、GENERIC_EXECUTE の無いハンドルの PAGE_EXECUTE_READ は 5。閉じたハンドルとイベントは 6。PAGE_NOACCESS は 87、PE でないファイルの SEC_IMAGE は 193、SEC_RESERVE と SEC_COMMIT は成功。
- 見え方の範囲は切り上げない大きさで確かめる: 0x12345 バイトの写像の位置 0x10000 から 0x2345 は置け、0x2346 は 5。VirtualQuery の大きさはページへ切り上げる。PAGE_READONLY の写像への READ|EXECUTE は 5。
- 最後のページの写像の大きさの後ろには、ファイルの続きが見える (ファイルの終わりの後ろは 0)。
- WriteFile の内容は見え方に見える (書くまで共有の見え方の写したページには見えない)。終わりを越えて伸ばした書き込みも、最後のページの中なら見え、写像の大きさは変わらない。
- 写像か見え方が残る間: 縮める SetEndOfFile・CREATE_ALWAYS・TRUNCATE_EXISTING・先への CopyFileA は 1224 で何も変えない。同じ長さと伸ばす SetEndOfFile・DeleteFileA・MoveFileA・MoveFileExA の置き換え・元からの CopyFileA は成功し、見え方の中身は残る。ファイルのハンドルを閉じた後は、共有を許さずに開くこともできる。

## 初期化ファイル (GetPrivateProfileStringA・GetPrivateProfileIntA、guest/profile.golden、808)

- 区切り (`\`・`/`) もドライブも無いファイルの名前は Windows のディレクトリから探す (現在のディレクトリに在っても既定の値で
  ERROR_FILE_NOT_FOUND)。`.\名前` と完全な名前は現在のディレクトリから読む。
- `;` で始まる行は注釈、`=` の無い行は鍵でない (一覧にも出ない)。節の名前・鍵・値・引数の節と鍵の名前は前後の空白と
  タブを除く。値が同じ引用符 (`"`・`'`) で囲まれていれば外し、対にならない `"` は残す。値は最初の `=` の後の全て。
  最後の行は CR LF が無くてもよい。
- 節と鍵の名前は ASCII の大文字と小文字を区別しない。同じ名前の節 (Main と main) は最初だけを読み (後の節の鍵は無い)、
  同じ鍵は最初が勝つ。鍵の一覧は重なる鍵も、節の一覧は重なる節も全て出す。
- 見つけた値は最後のエラーを 0 にする (空の値も)。既定の値はファイルが在っても ERROR_FILE_NOT_FOUND で、後ろの空白を除き、
  NULL なら空。
- 入らない値: `大きさ - 1` 文字と 0、`大きさ - 1` を返して ERROR_MORE_DATA (既定の値なら ERROR_FILE_NOT_FOUND)。
- 一覧 (鍵か節が NULL): 名前を 0 で終えて並べ最後に 0。入れば 0 を含めた並びの長さ (最後の 0 を除く) で最後のエラーは 0。
  入らなければ `大きさ - 2` バイト (名前の途中でも切る) と 0 を二つで `大きさ - 2`、ERROR_MORE_DATA。
- GetPrivateProfileIntA: 符号、`0x` の 16 進、10 進を数字でない文字まで (`42abc` は 42、`abc` は 0)、4294967295 は
  0xFFFFFFFF、`-17` は 2 の補数。空や空白だけの値は既定の値で最後のエラーは 0、無ければ既定の値で ERROR_FILE_NOT_FOUND。

## 初期化ファイルへ書く (WritePrivateProfileStringA、guest/profwrite.golden、CI の Windows、2026-12-25)

- 答えは 1 で最後のエラーは変えない。無いファイルは作る (消すだけでも空のファイルができる)。三つとも NULL はファイルに触れず 0 と
  ERROR_FILE_NOT_FOUND。
- 書いたファイルはどの行も CR LF で終わる。名前は前後の空白とタブを除き、大文字と小文字を区別せず、最初の一つを扱う。値はそのまま。
- 値を替えると `=` までと値の後の空白とタブが残る。
- 節の終わりは、次の節があればその前の最後の中身の行 (空行と `;` の行でない行) の後、無ければファイルの終わり。足す鍵はそこへ、
  足す節はファイルの終わりへ。節を消すと節の行からその終わりまでが消え、後ろの空行と注釈は残る。
- SkiFree 16bit はコースを滑り終えると成績を `entpack.ini` へこの関数で書く。

## 動的な回数と記録なしの旗のクリティカルセクション (guest/spinzero.golden、808、2026-12-22、3 回同じ、体験版 35b2 の mono.dll)

- RTL_CRITICAL_SECTION_FLAG_NO_DEBUG_INFO (0x01000000) は DebugInfo を -1 のままにする。
- 動的な回数の旗のあるセクションは、争って待つと回数が 100 を超えていれば 1 減り、100 以下なら変わらない。

## 名前付きのパイプの同期の端 (guest/npname.golden・npstate.golden・npmessage.golden、CI の Windows、2026-12-23)

- 名前は `\\.\pipe\` の下。`.`・`..`・空の部分を畳み、終わりの点と空白を捨て、大文字と小文字を区別しない。`\\?\` の名前は書いたまま。
  260 文字以上の名前は ERROR_PATH_NOT_FOUND。
- 二つ目からの CreateNamedPipeA は、数を使いきっていれば ERROR_PIPE_BUSY が先、FILE_FLAG_FIRST_PIPE_INSTANCE と向きの違い
  (ERROR_ACCESS_DENIED) が後。CreateFileA は、流れない向き (ERROR_ACCESS_DENIED) が先、空きが無い (ERROR_PIPE_BUSY) が後。
- SetNamedPipeHandleState の知らないビット (3 より大きい値) は、ハンドルを見る前に ERROR_INVALID_PARAMETER。権利の無い端は、切られた端
  より先に ERROR_ACCESS_DENIED。自分の書いたものが読まれていない端を PIPE_NOWAIT にすると ERROR_PIPE_BUSY。
- TransactNamedPipe は、置ける量を超えて書き、PIPE_NOWAIT の端でも返事を待つ。返事に読み残しがあれば ERROR_MORE_DATA。
- DisconnectNamedPipe は読まれていないものを捨て、クライアントの端は ERROR_PIPE_NOT_CONNECTED になる。サーバーの端を閉じただけなら、
  書いたものは読めて、その後は ERROR_BROKEN_PIPE。
- WaitNamedPipe は、相手を待つパイプが一つできると同じ名前を待つ全てのスレッドを起こす (空きは取らない)。サーバーの端が全て閉じると、
  クライアントの端が残っていても ERROR_FILE_NOT_FOUND で起こす (guest/npopen.golden)。
- GetFileAttributes はパイプの名前を一度開いて閉じるので、相手を待つパイプを一つ使ってしまう。
- CallNamedPipe は、開けなければ WaitNamedPipe を一度待って開き直し、それでも開けなければ開く方の最後のエラー (空きが無ければ
  ERROR_PIPE_BUSY) で、時間切れは返さない (guest/npcall.golden)。

## 地域の名前の関数 (guest/localesex.golden・lcdump.golden)

- EnumSystemLocalesEx(LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL): 913 の地域を列挙の順に、中立なら 0x11、特定なら 0x21 の
  旗で呼ぶ。LOCALE_ALTERNATE_SORTS は並べ方だけが違う 15 の地域を旗 4 で呼ぶ (guest/localealt.golden)。NULL の呼び戻しは ERROR_INVALID_PARAMETER。
- GetLocaleInfoEx: 名前は大文字と小文字を区別しない。NULL と !x-sys-default-locale は利用者の既定。大きさ 0 は要る
  単位の数、足りない入れ物は何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER、知らない種類は ERROR_INVALID_FLAGS。
- GetLocaleInfoEx の中立の名前 "ja"・"en" (guest/localedef.golden の def.ja.*・def.en.*): ja-JP・en-US と違うのは六つの種類
  だけ: LOCALE_SLANGUAGE (2)・LOCALE_SLOCALIZEDDISPLAYNAME (0x72)・LOCALE_SNATIVEDISPLAYNAME (0x73) は国の名前を付けない
  ("Japanese"・"日本語")、LOCALE_SNAME (0x5c) は "ja"・"en"、LOCALE_SPARENT (0x6d) は空、LOCALE_INEUTRAL (0x71) は 1。
- GetLocaleInfoW (guest/localedef.golden の wsame.*・wshort.*): 0x411・0x409・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・
  0 は、その名前 (0 と既定の二つは既定の地域) の GetLocaleInfoEx と全ての種類で同じ答え。足りない入れ物は何も書かずに
  0 と ERROR_INSUFFICIENT_BUFFER。
- GetUserDefaultLocaleName: 既定の地域の名前 (ja-JP・en-US) を書いて 6。足りない入れ物は大きさ - 1 単位と 0 を書いて
  0 と ERROR_CANNOT_COPY (266)。大きさ 0 か NULL は何も書かずに 0 と 266。

## 地域の番号と名前 (guest/localeids.golden・localetab.golden・localeform.golden、CI の Windows、2026-12-22)

- 表に無い名前は、形が正しければ 0x1000、正しくなければ 87。形の規則は約 9,000 通りの名前で測り、別名の表も localeform.golden から作る。
- 表に無い名前の `_` は決まった所にしか置けないが、正しいと一度答えた名前は覚えられ、その後は `-` を `_` にした名前も正しい (guest/localecache.golden)。
  同じ問いの答えが、前に問うた名前で変わる。
- 国の無い地域は、LOCALE_ALLOW_NEUTRAL_NAMES が無ければ既定の国の地域。足りない入れ物には入る所までと終わりの 0 を書いて 122。
  GetSystemDefaultLocaleName だけは 5 単位より小さい入れ物に書かない。
- CompareStringOrdinal は UTF-16 の単位を番号の順に (区別しなければ大文字にして) 比べ、違う単位より後ろを読まない。
- 8.3 の名前は大文字の OEM のバイトで数える。空の名前と `.`・`..` も使える。終わりの空白・二つ目の点・OEM に無い文字は使えない。

## 子のプロセス: CreateProcessA・GetExitCodeProcess・OpenEventA (guest/childproc.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- CreateProcessA(NULL, "\"自分\" child <hwnd>", NULL, NULL, FALSE, 0, NULL, NULL, &si{cb=68}, &pi) は TRUE で最後のエラーを 0 にし、PROCESS_INFORMATION のプロセスとスレッドのハンドルと二つの ID はどれも 0 でなく、子のプロセス ID は親と違う。
- 子の GetCommandLineA は渡したコマンド行と同じ長さ。子の OpenEventA(EVENT_ALL_ACCESS, FALSE, 親が作った名前) はハンドルを返す。
- 子が動いている間の GetExitCodeProcess は TRUE で STILL_ACTIVE (0x103)、最後のエラーを変えない。子が ExitProcess(7) で終わった後は、プロセスのハンドルとスレッドのハンドルの待機が WAIT_OBJECT_0 (最後のエラーを変えない)、GetExitCodeProcess と GetExitCodeThread がどちらも 7。終わったプロセスの待機は何度でも WAIT_OBJECT_0。CloseHandle はどちらも TRUE で最後のエラーを変えない。
- 無い実行ファイル ("sake-childproc-missing.exe") は FALSE と ERROR_FILE_NOT_FOUND (2) で、PROCESS_INFORMATION を書かない。
- 実行ファイルの名前の切り方 (引用符・空白の前までを短い順に)、.exe を足すこと、探すディレクトリの順は Windows の文書に従う (引用符で囲んだ完全な名前と、区切りの無い無い名前だけを測った)。

## 子のプロセスのいるときのプロセスの一覧の写し (guest/childsnap.golden、808、2026-12-22、3 回同じ)

- CreateProcessA で起こした子は、終わるまで写しに一つあり、親の番号は起こしたプロセス、スレッドは 1 つ、名前は実行ファイルの名前。子の写しにも自分と親が一つずつある (終了コード 0x3F)。
- 終わった子は、ハンドルを閉じる前でも写しに無い。
- CreateProcessA を呼んだ後の親のスレッドは 808 では 2 つ (最初の版の測定)。Windows が裏で作るスレッドなので、ゲストは親のスレッドの数を書かない。

## 完了ポート (guest/iocp.golden、CI の Windows (windows-2025)、2026-12-22)

- 知らせは古い順に、後から待ったスレッドへ渡る。ポートのハンドルを待つと、知らせが残る間だけ満たされ、知らせは減らない。
- 同時に動く上限に届いている間は、知らせが残っていても渡さない。受けたスレッドが別のことを待つか終わると渡す。
- hEvent の最下位のビットが立つ読み書きは、イベントを立てて知らせを積まない。FILE_SKIP_COMPLETION_PORT_ON_SUCCESS が省くのは TRUE で答えた転送だけで、997 で答えた読み込みは知らせる。
- ファイルは一度しか結べず、結んだポートを閉じた後でも 87。ファイルを閉じても、済んだ知らせは残る。
- 待つ間にポートを閉じると、GetQueuedCompletionStatus は FALSE と 735 で、値に 0、OVERLAPPED の番地に NULL を書き、転送量は触らない。

## 実在する DLL の一覧 (crates/sake-winload/src/system_dlls.txt)

- 808 (Windows 11 26300) の C:\Windows\SysWOW64 と C:\Windows の `*.dll` を小文字にした 2364 個 (2026-12-20)。PowerShell が
  名前を改行でつないだ ASCII の SHA-256 は `3303d6eb7b3083cbf8c99c8e36a10d00befb8de62fe5898f20e38594ddf0f873` (試験
  `system_dlls_are_the_measured_sorted_names` が数と並びを確かめる。ファイルはバイト順に並べ直したもの)。
- 32 ビットのプロセスの LoadLibraryA は名前だけならここを探すので、riched32.dll・riched20.dll・msftedit.dll・usp10.dll
  などは Windows では読める。sake は互換層が作らない名前のうち、この一覧にあるものを `UnservedSystemDll` で止め、
  無いものだけ NULL と ERROR_MOD_NOT_FOUND にする (`AbsentDll` の証を通す)。
- 体験版 2061 (WinRAR の自己解凍) は riched32.dll を読めれば使用許諾の欄を RichEdit に替え、読めなければ Edit のまま進む。
  4907 は usp10.dll を読み込む。

## 実行ファイルの入口から戻る (guest/entryret.golden、2026-12-22)

- 他のスレッドが動いている間に入口から戻ると、最初のスレッドだけが終わる。TLS の関数は DLL_THREAD_DETACH で呼ばれ、持っていた mutex は WAIT_ABANDONED で解ける。プロセスは続く。
- 最後のスレッドが開始関数から戻ると、そのスレッドで TLS の関数を DLL_PROCESS_DETACH で呼び、その戻り値でプロセスが終わる。
- CI の Windows で d3d7dev・d3d7draw が入口から戻ると、約 2,000 回に 1 回、スレッドプールのスレッドが残ってプロセスが終わらなかった (cdb で見ると最初のスレッドは無く、残りは NtWaitForWorkViaWorkerFactory で待つ)。ゲストは ExitProcess で終わる。

## 実行中のゲストの DLL の読み込み (guest/loadplug.golden)

- 完全な名前・相対の名前・`/` の区切りはどれも同じファイル。拡張子の無い名前は `.DLL` を補い、GetModuleFileNameA も `.DLL` を返す。
- import する DLL を先に初期化する (DLL_PROCESS_ATTACH、三つ目の引数 NULL)。成功した読み込みは最後のエラーを変えず、最後の DllMain の
  残した値が見える。読み込み済みなら DllMain は呼ばず、最後のエラーも変えない。
- 旗 0 は読み込む DLL のディレクトリを探さないので、隣の DLL を import していれば ERROR_MOD_NOT_FOUND。LOAD_WITH_ALTERED_SEARCH_PATH は探す。
- DLL_THREAD_ATTACH は置いた順 (読み込んだ DLL から import を辿る順。並べて読む DLL どうし、four の plugbase と plugside の順は
  動かすたびに変わったので、sake は幅優先にし、plugside の知らせは書かない)、DLL_THREAD_DETACH は初期化と逆の順。
- FreeLibrary で外す順は初期化の逆ではなく、放した DLL から import を並びの順に深さ優先に辿る順 (plugwide、plugtop、plugbase、plugside)。
  import された DLL は、読み込んだ数が残っていれば外れない。
- DllMain が FALSE なら、その DLL にも DLL_PROCESS_DETACH を送って外し、ERROR_DLL_INIT_FAILED。
- 無いファイル・無いディレクトリは ERROR_MOD_NOT_FOUND、イメージでないファイルと空のファイルは ERROR_BAD_EXE_FORMAT。

## 差し込みの無い文の FormatMessage (guest/fmtnoins.golden、808、2026-12-21、3 回同じ、体験版 35b2 の mono.dll)

- FORMAT_MESSAGE_IGNORE_INSERTS が無くても、差し込みの無い文の答え (長さ・文・最後のエラー・ALLOCATE_BUFFER のブロック) は有るときと同じ。
- 足りない入れ物の答えも同じ (W 版は大きさ - 1 単位までと 0、A 版は何も書かない。ERROR_INSUFFICIENT_BUFFER)。

## 待機可能タイマ (guest/waittimer.c、808 で測定)

- CreateWaitableTimerA (名前無し、手動も自動も) は止まって合図の無いタイマを作り、最後のエラーを 0 にする。
- SetWaitableTimer は成功で最後のエラーを 0 にし、合図を解く (合図したタイマに 10 秒の期限を設定すると、0 ミリ秒の待ちは WAIT_TIMEOUT)。期限 0 (絶対の 1601 年) は過ぎた期限としてすぐ合図する。
- CancelWaitableTimer は動いているタイマにも止まったタイマにも TRUE を返し、最後のエラーを変えない。合図した状態は解かない。
- 周期 (waitcycle.golden、2026-12-22、808。下調べは 40 回の待ちの間隔): 期限に周期を足していった名目の期限ごとに、その以後の最初の時計の割り込みで合図が立つ。
  既定の間隔 (15.625 ミリ秒) では、周期 1〜15 は割り込みごと、20 は 15.6・15.6・15.6・31.2 ミリ秒の繰り返しで平均 20 ミリ秒。
  timeBeginPeriod(1) の間は、周期の通り。動いているタイマも、timeBeginPeriod と timeEndPeriod の後は新しい間隔に従う。
- 自動のタイマに溜まる合図は一つ。何周期も遅れて待つと、一度だけすぐ解け、次は次の名目の期限まで待つ。
- 負の周期は ERROR_INVALID_PARAMETER で FALSE。取り消しは、手動のタイマの立った合図を残す。
- タイマでないハンドル (イベント)・NULL・閉じたハンドルへの SetWaitableTimer と CancelWaitableTimer は FALSE と ERROR_INVALID_HANDLE。
- 自動のタイマは待ちが一つ成立すると合図を解く。手動のタイマは合図したまま。
- WaitForSingleObjectEx は APC が無ければ警告可能でも WaitForSingleObject と同じ答え (NULL は WAIT_FAILED と ERROR_INVALID_HANDLE)。
- 通知の時刻 (診断 waitgrid、QPC 10 MHz で 10 回ずつ。golden にはしない): timeBeginPeriod(1) の間、割り込みの直後からの 0.5 ミリ秒は約 1 ミリ秒、1.5 ミリ秒は約 2 ミリ秒、1 ミリ秒は 1 か 2 ミリ秒、10 ミリ秒は約 10 ミリ秒で解ける (Sleep(1) は 2 ミリ秒が多い)。期限以後 (同じ時刻を含む) の最初の割り込みで通知し、Sleep の「後の最初の割り込み」とは違う。timeEndPeriod の後は 15.625 ミリ秒の格子 (1 ミリ秒は約 14.6 ミリ秒、16 ミリ秒は約 30 ミリ秒)。

## 後から読み込む完全な名前の DLL (guest/loadpath.golden)

- 測り方: 808 (Windows 11) で自分の実行ファイルに DLL の印を付けて入口を DllMain に替えた写しを書き、LoadLibraryA で読み込む (3 回同じ)。
- 無いファイルと無いディレクトリは NULL と 126。空・文字・`MZ` の 2 バイトだけのファイルは NULL と 193。
- DllMain は (基底, 1, NULL)。入ったときの最後のエラーは LoadLibraryA を呼ぶ前の値、戻ったときは DllMain が残した値。望む基底が
  埋まっていれば再配置する。
- FALSE を返すと (基底, 0, NULL) でもう一度呼んでから外し、NULL と 1114。その後のファイルは消せる。
- 読み込んである間は、同じパス (大文字と小文字は問わない、拡張子が無ければ `.dll`) でもファイルの名前だけでも同じ基底で、数が
  一つ増え、最後のエラーは変わらない。
- GetModuleHandleA はファイルの名前か完全な名前で見つかり、別のディレクトリの同じ名前は 126。GetModuleFileNameA は渡した綴り。
- スレッドの初めと終わりは DllMain(基底, 2 / 3, NULL)。初めに入ったときの最後のエラーは 808 が 0、CI の Windows Server 2025 が 0xBB (scripts/ci/windows-2025/loadpath.diff)。
- FreeLibrary は数を減らして TRUE で、0 になれば DllMain(基底, 0, NULL) を呼んでから外す (最後のエラーは DllMain が残した値)。外した
  ハンドルは FALSE と 126。
- 読み込んだまま ExitProcess すると DllMain(基底, 0, NULL でない値)。

## 新しい形のスレッドの置き場 (guest/tpwork.golden・tpgroup.golden・tptimer.golden、CI の Windows (windows-2025)、2026-12-22)

- 作る関数は、環境の版を断らない (0 から 4)。優先は版 2 から見て、3 以上は NULL と 87。関数の NULL と、1・2 の他のフラグは、最後のエラーを 87 にして 0xC000000D の例外 (続けられる、引数なし)。他の関数の NULL も同じ例外だが、SetThreadpoolWait と CloseThreadpoolWait の NULL だけは読むアクセス違反。
- 一つのスレッドの置き場では、優先の高い順、同じ優先なら頼んだ順に動く。同じ仕事を続けて頼んでも一回分ずつ並び直す: a・a・b・a・b・b と頼むと a・b・a・b・a・b と動く。
- スレッドの上限より下限が大きければ、下限の数だけ同時に動く。後から上限を下げても下限が効き、下限を 0 に戻すと上限に戻る。
- 上限 0 は決まらない: スレッドが二つ残る置き場では二つ動き、一つに減らした後では一つも動かない。sake は扱わない。
- 閉じた置き場では、動いている関数は続くが、閉じる前に頼んで始まっていない仕事も、後から頼んだ仕事も動かない (待つと戻らない)。
- 組を片付けると、取り消しの関数は cancel が FALSE でも、もう動き終えた仕事や置いただけのタイマーと待ちにも呼ばれる。先に閉じた物には呼ばれない。まだ始まっていない TrySubmitThreadpoolCallback の仕事には、呼ばれない回と、一回呼ばれる回がある (2026-12-23 の CI)。一つずつ、取り消しの関数、終わりの関数の順で、作った順に進む。終わりの関数は最後に手放したスレッドで動くので、動いているか取り出しかけの仕事では、置き場のスレッドが後になって、そちらで並んで呼ばれることもある (2026-12-23 の 02:20Z の run)。
- IsThreadpoolTimerSet は、一度きりのタイマーが動いた後も TRUE。SetThreadpoolTimerEx の答えは、まだ来ていない期限があったかで、動いた後は FALSE。取り消して待つと期限も外れる (取り消さずに待てば残る)。
- タイマーの期限 0 と過ぎた時刻はすぐに動く。間隔より関数が長ければ重なって動く。
- 待ちは一度だけ動く。期限 0 でも、合図された対象は合図 (0) として受け、合図を取る。置き直すと前の対象の合図は取られない。済んだが動いていない分が二つあれば、それぞれの答えが順に渡る。
- 待ちに置けないハンドルは、続けられない 0xC000070A の例外で、引数は状態・ハンドル・待ち・0・関数。状態は、無いハンドルが 0xC0000008、mutex が 0xC00000F1、写像と、SYNCHRONIZE の権利の無いスレッドが 0xC0000022。
- CallbackMayRunLong は、一つのスレッドの置き場では FALSE と 565。二度目と、環境で長いと言った仕事の中からは例外。SetEventWhenCallbackReturns などの二度目も例外で、一度目に渡した物は残る。

## 日付と時刻の書式 (guest/datefmt.golden・eradate.golden、CI の Windows、2026-12-22)

- 断る順は、大きさと地域の 87、A 版の書式の読み、旗の 1004、日付か時刻と 256 単位からの書式の 87。W 版の書式は日付か時刻より先に読む。
- 日付の関数は日付の欄だけ、時刻の関数は時刻の欄だけを読んで確かめる。曜日は日付から決め直す。秒は 60 まで受け付ける。
- 足りない入れ物は 122 で、A 版は収まるバイトまで書き、W 版は書かない。A 版は答えが 128 文字から最後のエラーを 0 にする。

## 時差の決まりを渡した時刻の変換 (guest/zones.golden、CI の Windows、2026-12-22)

- 夏時間は二つの切り替えの月が両方 0 でないときだけ。無ければ標準のずれも足さない。年を書いた切り替えは、他の年でもその日付と比べる。
- 世界時からの変換は Bias だけで変えた地方時の年の切り替えを世界時で比べ、地方時からの変換は渡した年の切り替えを地方時で比べる。
  無い時刻も二度ある時刻も夏時間になる。変える時刻は決まりより先に読む。
- SetTimeZoneInformation で時差 -15 だけを置いた後の GetDynamicTimeZoneInformation (診断、golden にはしない) は、鍵の名前が空で
  DynamicDaylightTimeDisabled が 1、答えは TIME_ZONE_ID_UNKNOWN。sake はホストの時差に合う地域の名前が無いとき、これと同じ答えにする。

## 時間帯の名前 (GetTimeZoneInformation、英語版 Windows Server 2025)

- tzutil で地域を選んで測った。夏時間の無い地域の StandardName は鍵の名前と同じで、違うのは三つ: `UTC` は `Coordinated Universal Time`、
  `Singapore Standard Time` は `Malay Peninsula Standard Time`、`Cape Verde Standard Time` は `Cabo Verde Standard Time`。
- DaylightName は StandardName の `Standard` を `Daylight` にしたもの (`UTC`・`UTC+13`・`UTC+12`・`UTC-02` は同じ)。戻り値は 0、
  切り替えの日付は 0。
- 日本語版 Windows (表示の言語 ja-JP) の名前は、時間帯の一覧 (TimeZoneInfo の StandardName と DaylightName) で測った。表は
  `sake-kernel32-core` の `zone/names.rs`。現在の時間帯 (東京) は GetTimeZoneInformation も同じ「東京 (標準時)」「東京 (夏時間)」を返す。

## 暦の情報の列挙 EnumCalendarInfoA (calinfo.golden・calera.golden、英語版 Windows)

- 地域の暦: 英語 (米国) 1・2、日本語 (日本) 1・3・2 (ENUM_ALL_CALENDARS の順)。地域に無い暦は ERROR_INVALID_PARAMETER
- 種類 1..=0x37 の外 (0・0x38..0x3F・0x1000) は ERROR_INVALID_FLAGS で、暦の誤りより先
- 文字列は地域の ANSI コードページ。CAL_USE_CP_ACP と CAL_RETURN_NUMBER は既定の ANSI コードページ (英語版では漢字が `?`)
- 呼び戻しが 0 を返すと残りの暦も止まり TRUE。呼び戻しの後に最後のエラーを書き換えない
- 和暦の元号をプロセスで初めて読む問い合わせは最後のエラーを 0 にする (呼び戻しの前)

## 根の完全な名前 (guest/instcalls.golden、2026-12-22、808、体験版 c02c)

- GetFullPathNameA は、`C:\`・`C:/`・`\`・`C:\Windows\..` のどれにも `C:\` (長さ 3) を答え、綴りの文字 (`c:`) は変えない。ファイルの部分のポインタは NULL、最後のエラーは変えない。
- 大きさ 3 のバッファには足りないので、終わりの NUL を含む 4 を返し、バッファとファイルの部分のポインタに触らない。

## 渡した文への差し込み (fmtinsert)

- FORMAT_MESSAGE_FROM_STRING は `%番号` と `%番号!書式!` へ、1 からの位置の引数を差し込む。`%%` は `%`、`%0` はそこで文を終える。va_list の引数は使った最も後ろの番号まで進む。
- 答えが空なら 0 を返し、最後のエラーは 0xEB で、入れ物は変えない。

## 画面の言語 (guest/uilang.ja-golden、808 日本語版、2026-12-20)

- GetUserDefaultUILanguage・GetSystemDefaultUILanguage・GetSystemDefaultLangID は三つとも 0x0411 を返し、最後のエラーを変えない。英語版の CI の値は guest/uilang.golden (CI の Windows で取る)。

## 番地の値の待ち (guest/waitaddr.golden、CI の Windows (windows-2025)、2026-12-22)

- WaitOnAddress・WakeByAddressSingle・WakeByAddressAll は kernelbase (api-ms-win-core-synch-l1-2-0) だけが書き出す。kernel32 からの GetProcAddress は NULL と 127。
- 大きさは 1・2・4・8 だけで、他は番地に触れずに FALSE と 87。境界に合わない番地も待てる。値が違えば待たずに TRUE、時間切れは FALSE と 1460。TRUE は最後のエラーを変えない。
- 起こされれば値が変わっていなくても TRUE。値が変わっただけでは起きない。起こす側は番地に触れず (NULL でもよい)、待つスレッドの無いときに起こした分は残らない。WakeByAddressSingle は先に待ったスレッドから起こす。
- 起きるのは同じ番地を待つスレッドだけで、待つ大きさは関わらない (隣のバイトを待つスレッドは起きない)。
- 8 バイトの値は LOCK CMPXCHG8B で読むので、書けない番地では書くアクセス違反 (4 バイトは読むだけのページで待てる)。
- 読めない番地で抜けると、ntdll の待つスレッドの列に消えたスタックの記録が残り、同じ列 (番地 32 バイトごと) の後の呼び出しは終わらないことがある。sake は列に加える前に値を読むので残らない。

## 空の名前・根を消す・探す順 (guest/mmiowide.golden・mmioname.golden・bestfit.golden、CI の Windows、2026-12-22)

- GetFullPathNameA の空の名前は 0 と ERROR_INVALID_NAME (0x7B)。DeleteFileA の根と `.` は ERROR_ACCESS_DENIED (5)。
- SearchPath の既定の並びは、実行ファイルの所、現在の所、system32、System、Windows、PATH。ドライブか区切りで始まる名前と、始めの部分が
  `.` か `..` の名前は現在の所からだけ。中にディレクトリを含む名前は並びの全てで探す。
- WideCharToMultiByte の既定の変換 (1252) は、表に無い文字の一部を似た文字のバイトにする (U+0100 は `A`)。全ての単位の表は
  guest/bestfit.golden で、他は `?`。組のサロゲートは `?` 二つ。user32 の CopyAcceleratorTableA でも、全ての単位で同じ結果になる。
- 1252 の変換 (guest/western.golden、CI の Windows): 旗の決まりは 932 と同じ。U+0080〜U+009F のうち 1252 に文字のある所と代用の単位は既定の文字。文字の無いバイト 81・8D・8F・90・9D は同じ値の単位と行き来し、MB_ERR_INVALID_CHARS でも誤りにならない。
  MB_COMPOSITE は 60 個の文字を基底の文字と記号に分ける (Unicode では分かれない Ø・ø も O・o と U+0338 になる)。

## 警告可能な待ちと QueueUserAPC (guest/apcwait.golden、2026-12-23)

- 積んだ手続きは、そのスレッドが警告可能に待つ所 (SleepEx・WaitForSingleObjectEx・WaitForMultipleObjectsEx) で積んだ順に全て呼ばれ、待ちは 0xC0 (WAIT_IO_COMPLETION) を返す。0 ミリ秒でも呼ぶ。警告可能でない待ちは呼ばず、手続きは残る。
- 待つ物が既に合図していても手続きが先で、合図は次の待ちに残る (signaled)。
- 数とハンドルの誤りは手続きより先に見つかり、手続きは残る (queue bad)。
- 手続きの中で積んだものも同じ待ちの中で呼ばれる (nested requeue)。手続きの中の警告可能な待ちは、残りの手続きを先に呼ぶ (nested wait)。
- 手続きの変えた最後のエラーは待ちの後に残る (queue error)。
- 始まっていないスレッドに積んだ手続きは開始関数の前に呼ばれる (other resumed)。終わったスレッドは ERROR_GEN_FAILURE、THREAD_SET_CONTEXT の無いハンドルは ERROR_ACCESS_DENIED、NULL とイベントのハンドルは ERROR_INVALID_HANDLE (other)。
- GetQueuedCompletionStatusEx は、受けられる知らせがあればそれが先で、手続きは残る。無ければ手続きを呼んで FALSE、最後のエラー 192、数は 0 (port)。
- 待っている他のスレッドに積むと、待っていた物を取らずに解ける。mutex と完了ポートの知らせは、後の待ちがそのまま受け取れる (blocked)。
- 自分のプロセスとスレッドは、疑似ハンドルでも写したハンドルでも期限まで待って WAIT_TIMEOUT。SYNCHRONIZE の無いプロセスのハンドルは ERROR_ACCESS_DENIED。WaitForMultipleObjectsEx は疑似ハンドルを ERROR_INVALID_HANDLE で断る (self)。

## 合図してから待つ SignalObjectAndWait (guest/signalwait.golden、2026-12-25)

- 誤りは、合図するハンドルが無い (6)、待つハンドルが待てない (無ければ 6、権利が無ければ 5)、合図できない (種類が違えば 6、権利が無ければ 5、最大のセマフォは 298、持っていない mutex は 288) の順に確かめる。誤りがあれば合図しない (order)。
- 疑似ハンドルは待つ側に使える。合図する側では、有るが合図できない物になる (joined thread、order process)。
- 合図した後に積まれた手続きを配るので、WAIT_IO_COMPLETION で戻っても合図は立っている (joined alertable)。

## 関数の入口の機械語 (guest/apistub.golden、808、2026-12-21、体験版 0b71)

- KERNELBASE へ移すだけの kernel32 の関数 (VirtualAlloc・VirtualProtect・GlobalAlloc・LoadLibraryA・MapViewOfFile・lstrlenA) の入口は `8B FF 55 8B EC 5D FF 25 <番地> CC CC CC CC`。CreateFileA・ReadFile などは `FF 25 <番地> CC ..` で、入口の 8 バイトに 0xCC がある。椎名里緒 (0b71) は入口の 8 バイトに 0xCC があると起動しない。sake の関数の入口は全て前の形。
- 入口のページの VirtualQuery は MEM_COMMIT・PAGE_EXECUTE_READ・MEM_IMAGE、確保の時の権限は PAGE_EXECUTE_WRITECOPY。

## 待てるタイマの完了の手続きと理由 (guest/timerapc.golden)

- 完了の手続きは、期限が来たら設定したスレッドの APC に積まれ、警告可能な待ちで呼ばれる。渡る二つの値は期限の FILETIME の下位と上位。
- 呼ばれる前に取り消すか設定し直すと呼ばれない。最後のハンドルを閉じても、積んだ手続きは呼ばれる。
- 設定したスレッドが終わると、手続きのあるタイマは止まる。手続きの無いタイマは止まらない。
- `SetWaitableTimerEx` に理由 (REASON_CONTEXT) を渡すと、復帰の指定と同じく、成功して最後のエラーは ERROR_NOT_SUPPORTED (50)。
- 簡単な形の文字列は、NULL と空なら 87、奇数の番地なら 998。詳しい形はモジュールが NULL でも成功する。
- 理由は呼び出し元で旗、版、中身の順に読み、読めない番地は access violation。負の周期は理由を読む前に 87。理由はハンドルより先に確かめる。

## CreateFile2 (guest/create2.golden)

- 開き方ごとの答えと最後のエラーは CreateFileW と同じ。余分の引数の属性と旗は、CreateFileW の属性と旗の組と同じに働く。
- 余分の引数の dwSize が 24 より小さければ、ファイルに触れずに ERROR_INVALID_PARAMETER。大きい値は通る。

## OpenFile (guest/openfile.golden)

- OFSTRUCT は、失敗では nErrCode と szPathName だけを書く。成功で cBytes は 136。fFixedDisk と Reserved (ファイルの書いた時刻の MS-DOS の日付と時刻) は、ハンドルを返すときと OF_PARSE (時刻は 0) だけで書き、OF_DELETE と OF_EXIST では書かない。
- OF_DELETE と OF_EXIST の成功は 1。OF_EXIST は途中のディレクトリが無くても ERROR_FILE_NOT_FOUND で、OF_VERIFY を比べない。
- OF_VERIFY は OFSTRUCT の時刻がファイルと違えば、nErrCode と最後のエラーを 0 にして -1。
- 空の名前は ERROR_INVALID_DATA、OF_REOPEN の空の道筋は ERROR_PATH_NOT_FOUND、OF_PARSE は ERROR_INVALID_NAME のまま 0 を返す。
- 成功の nErrCode は最後のエラー (OF_CREATE で在ったファイルを空にすれば 183)。

## ReleaseSemaphore の数の誤り (guest/kernelrandom.golden、CI の Windows、2026-12-25)

- 正でない数は、ハンドルを調べる前に ERROR_INVALID_PARAMETER (閉じたハンドルや NULL でも 87。ERROR_INVALID_HANDLE にならない)。

## 置き場で受ける読み書き (guest/tpio.golden、CI の Windows、2026-12-26)

- `CreateThreadpoolIo` と `BindIoCompletionCallback` はファイルを一度だけ結ぶ。閉じた後も結んだままで、二度目と位置を渡さないファイルは 87、ファイルでないハンドルは 6。NULL のハンドルは `CreateThreadpoolIo` では例外 0xC000000D (最後のエラー 87)、`BindIoCompletionCallback` では 87 で FALSE。NULL の関数は `CreateThreadpoolIo` だけが例外にし、`BindIoCompletionCallback` は結ぶ。
- `CreateThreadpoolIo` の関数の結果は Win32 のエラー (ファイルの終わりは 38、取り消しは 995、切れたパイプは 109)。`BindIoCompletionCallback` の関数は同じ所に NTSTATUS (0xC0000011) を受ける。
- すぐに成功した読み書きでも関数は呼ばれる。すぐに失敗した読み書き (触れない受け取り先) では呼ばれない。
- `WaitForThreadpoolIoCallbacks` は、取り消さなければ済んでいない読み書きが済んで関数が戻るまで待つ。取り消すと待たずに戻り、その読み書きが後で済んでも関数は呼ばれない。

### 済んでいないものがある間の操作 (guest/tpioedge.golden、CI の Windows、2026-12-26)

- `WaitForThreadpoolIoCallbacks(io, TRUE)` は、その時までに知らせた数を捨てるだけで、特定の読み込みを指さない。続けて `StartThreadpoolIo` で次を始めると、二つの読み込みのうち先に済んだ方が関数を呼び、後の方は呼ばない。
- 済む前の `CloseThreadpoolIo` の後も、読み込みが済めば関数は呼ばれる。取り消して待ってから閉じれば呼ばれない。
- 済んでいない読み込みのある組の `CloseThreadpoolCleanupGroupMembers` は、`fCancelPendingCallbacks` が FALSE なら済んで関数が戻るまで戻らず、TRUE ならすぐに戻って関数は呼ばれない。

## プロセッサ番号・NUMA・IsWow64Process2・スピン回数・SList のまとめ入れ (guest/numaspin.golden)

- `GetNumaHighestNodeNumber` は 0 を書いて TRUE。`GetNumaNodeProcessorMask(0)` はシステムの親和性のマスク、`GetNumaNodeProcessorMaskEx(0)` は組 0 の同じマスク。ノード 1 はどちらも FALSE と ERROR_INVALID_PARAMETER で、出力先に何も書かない。成功では最後のエラーを変えない。
- `IsWow64Process2` は 32 ビットのプロセスに i386 (0x14C) と AMD64 (0x8664)、NULL のハンドルには 0 と AMD64 を書いて TRUE。
- `SetCriticalSectionSpinCount` は欄の上の 8 ビットを残して下の 24 ビットを置き換え、前の下の 24 ビットを返す。
- x86 の `InterlockedPushListSList` は `__fastcall` (stdcall で呼ぶと実機はアクセス違反で終わる)。`InterlockedPushListSListEx` は stdcall。どちらも深さに `count` を足し (項目の数と違ってもそのまま)、前の先頭を返す。

## モジュールの一覧の写し (guest/toolmod.golden)

- `Module32First` は実行ファイル。th32ModuleID は 1、放さない DLL (実行ファイル・kernel32 など) の数は 0xFFFF、実行中に読み込んだ DLL は読み込んだ数で、それが連れてきた DLL は 1。
- ANSI の `Module32Next` は th32ProcessID を書かない (入れ物の値のまま)。`Module32FirstW`・`Module32NextW` と ANSI の `Module32First` は書く。
- ANSI は名前とパスを終わりの 0 までしか書かず、W は欄の全てを 0 で埋める。
- dwSize が小さいと ANSI の Module32 は ERROR_INVALID_PARAMETER、W と `Process32FirstW` は ERROR_BAD_LENGTH。
- 別の種類の写しへの `Module32First`・`Process32FirstW` は ERROR_NO_MORE_FILES。モジュールの写しを無いプロセスの番号で作ると ERROR_INVALID_PARAMETER。
- kernel32 のパスは `C:\Windows\System32\KERNEL32.DLL`、ntdll と名前で読み込んだ winmm は `C:\Windows\SYSTEM32\` の下。

## TerminateThread (guest/termthread.golden)

- 止まっている・走っている・待っているスレッドと自分自身を終わらせて TRUE。最後のエラーは変えない。終了コードは渡した値で、終わったスレッドには TRUE を返すだけで変わらない。
- FLS の後始末の関数は呼ばない。持っていたミューテックスは放棄 (WAIT_ABANDONED) になり、クリティカルセクションは持たれたまま残る。
- 待っていた自動リセットのイベントは、後で合図しても終わったスレッドに取られない。
- 閉じたハンドル・NULL・イベントのハンドルは ERROR_INVALID_HANDLE。

## パイプの両端のプロセスの番号と Toolhelp32ReadProcessMemory (guest/procmisc.golden)

- GetNamedPipeServerProcessId・GetNamedPipeClientProcessId は、片端を閉じた後も両方の番号を答える。無名のパイプも同じ。
- クライアントの居ないサーバーの端のクライアントの番号は ERROR_NOT_FOUND。切られたクライアントの端は ERROR_PIPE_NOT_CONNECTED。閉じたハンドルと NULL は ERROR_INVALID_HANDLE。
- Toolhelp32ReadProcessMemory は番号 0 と無い番号が ERROR_INVALID_PARAMETER。大きさ 0 は TRUE、読めない番地は ERROR_PARTIAL_COPY。

## 資源の書き換え (BeginUpdateResource・UpdateResource・EndUpdateResource、guest/upres.golden)

- Begin は、無いファイルは 2、ディレクトリと読み取り専用・隠し・システムの属性のファイルは 19、共有できないハンドルがあれば 32、PE でなければ 193。
- 開いていないハンドルは GlobalLock と同じに扱う。下 3 ビットが 4 の値と 0x80000000 以上の値は UpdateResource が 87、End は捨てるなら TRUE、捨てないなら 6。他の値は固定のブロックの番地として 0x18 バイト先を読み、読めなければ例外。A 版は文字列を直してからハンドルを見て、W 版はハンドルを見てから文字列を読む (guest/rawptrk.golden)。
- UpdateResource の名前は ASCII の英小文字だけを大文字にする。`#12` はそのままの文字列。無い資源を消すと FALSE 87 で、以後の UpdateResource と End は 1359 (End は閉じない)。
- End は一時ファイルと置き換えるのと同じで、他のハードリンクは前の中身のまま、属性は ARCHIVE、時刻は新しい (トンネリングしない)。ファイルが開かれていれば 110、動いている実行ファイルと途中で読み取り専用にしたファイルは 5、PE でなくなっていれば 30。
- 書き直した資源の節は、版 4.0 のディレクトリを根から段ごとに、葉、名前の文字列 (種類ごとに種類、その名前)、内容の順。内容は 4 バイトに揃え、詰め物と節の残りは `PADDINGXXPADDING`。葉のコードページは 1252。
- 資源の節は名前が `.rsrc` の節で、無ければ名前が `.reloc` の節の前 (無ければ末尾) に足す。`.reloc` の節が動けば再配置のディレクトリを移す。データディレクトリのほかの番地は変えない。節の表が収まらなければ見出しを広げる。末尾の後ろの中身は、デバッグの項目が資源の節より後ろを指すところから残す。

## SetThreadLocale (guest/thrlocale.golden)

- 呼んだスレッドだけの地域が変わり、新しいスレッドは既定の地域から始まる。
- 0・0x400・0x800・0xC00・0x1000 は既定の地域に戻る。中立の地域 (9・0x11)・不変の地域 (0x7F)・並べ方の指定 (0x10407) はそのまま覚える。0xFFFF と 0x70409 は ERROR_INVALID_PARAMETER で地域は変わらない。
- CP_THREAD_ACP は設定した地域の ANSI コードページになる (ja-JP は 932、de-DE は 1252)。GetACP は変わらない。

## CreateProcessW と WinExec (guest/procw.golden)

- CreateProcessW は CreateProcessA と同じ答え方で、子のコマンド行は渡した UTF-16 のまま。子の STARTUPINFO の旗は 0。
- WinExec は起こせれば 33 で最後のエラーは 0。子の STARTUPINFO は STARTF_USESHOWWINDOW と渡した表示の指定。無い実行ファイルは ERROR_FILE_NOT_FOUND (2) を返して最後のエラーにも置く。

## HeapLock・HeapUnlock・HeapWalk (guest/heaplock.golden)

- HeapLock と HeapUnlock は TRUE で最後のエラーを変えない。重ねて入れ、同じ数だけ出るまで他のスレッドは待つ。
- 錠を持つ間、他のスレッドの HeapAlloc・HeapReAlloc・HeapFree・HeapValidate・HeapCompact・HeapLock、Local・Global の確保・解放・伸縮・大きさは待つ。HeapSize・HeapWalk と HEAP_NO_SERIALIZE の呼び出し、HEAP_NO_SERIALIZE で作ったヒープは待たない。
- プロセスのヒープの 16 KiB までの確保と解放は、低断片化ヒープに入ると錠を取らずに済むことがある (実行ごとに変わる)。sake はいつも錠を取る。
- HeapWalk は領域・ブロックと空いた範囲 (番地の順)・確定していない範囲を並べ、終わりは ERROR_NO_MORE_ITEMS (259)。見出しの長さと区画の中の詰め方はヒープの作りで違う。

## GetLogicalProcessorInformationEx (guest/lpix.golden・guest/lpixwide.golden)

- 項目は種類と長さで始まる。GROUP_AFFINITY を持つ項目は 32 ビットで 44・キャッシュ 52・グループ 76、64 ビットで 48・56・80 バイト。
- 一覧はパッケージ、コアごとにコア・モジュール・L1 のデータ・L1 の命令・L2 (L3 は最初のコアの後)、節、グループの順。ダイは一覧に無い。種類 6 は節の項目を返す。
- 入れ物が足りなければ ERROR_INSUFFICIENT_BUFFER と要る長さ。32 ビットは入る項目を丸ごと書き、64 ビットは何も書かない。
- 32 ビットはコア・パッケージ・ダイ・モジュールの項目の GROUP_AFFINITY の予約 6 バイトを書かない。
- 大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER。知らない種類 (8・9・0x100) は ERROR_GEN_FAILURE で、64 ビットだけ大きさに 0 を書く。

## CreateRemoteThread と CreateRemoteThreadEx (guest/crthread.golden)

- 自分のプロセスの疑似ハンドルと OpenProcess のハンドルでは、CreateThread と同じようにスレッドができる。CREATE_SUSPENDED なら ResumeThread まで走らない。
- OpenProcess で求めた権利は問わない (PROCESS_CREATE_THREAD を欠いても、それだけでも成功する)。
- NULL、スレッドのハンドル、イベント、閉じたハンドルは ERROR_INVALID_HANDLE で 0 を返し、ID は書かない。
- CreateRemoteThreadEx は属性の並びが NULL なら CreateRemoteThread と同じ。

## VerLanguageNameA・W の容量と終端 (guest/verlang.golden・guest/verlang.ja-golden)

Windows CI (windows-2025、x86、CP1252) では言語 ID 0411 の全長は A・W ともに 16、0409 はともに 23。
容量 0..32 の戻り値は全長と max(容量 − 1, 0) の小さい方。容量 0 では書かず、容量 1 では A だけが
NUL を書く。容量 2 以上では両方とも先頭から戻り値の長さまでが全長の出力と一致し、その直後は NUL。
指定容量を超えた領域の印は全件で残った。

英語の画面の名前は 65536 個の言語 ID の全部を測った (guest/verlangids.golden)。名前のある ID は 937 個で、他は
"Language Neutral"。見るのは ID の下の 16 ビットだけで、version.dll も同じ名前を返す。A は名前を CP1252 の似た文字にした
もの (Māori は Maori)。最後のエラーは変えず、受け取り先に書けなければ access violation。

日本語 Windows、x86、ANSI コードページ 932。ゲストは言語 ID 0411 と 0409 で容量 0..32 を試した。
十分な容量なら 0411 は A で 13 バイト、W で 8 単位、0409 は A で 11 バイト、W で 7 単位を返した。
長さは終端を含まない。表示名の長さは表示言語で変わる。

- 容量 0 では両方とも 0 を返し、出力先を変えない。容量 1 では両方とも 0 を返すが、A は先頭に NUL を書き、W は先頭の 0x5555 を残す。
- A は終端 1 バイトを残して収まる最長の文字列の先頭部分を返す。2 バイト文字を途中で切らない。0411 の容量 3、4、5、6 では順に 2、2、4、4 バイトを書き、その直後に NUL を置く。
- W は容量 2 以上で、全長と容量から 1 を引いた数の小さい方だけ UTF-16 の単位を書き、直後に NUL を置く。サロゲート対を途中で切る場合は測れていない。
- 別の x86 測定で 0411、0409、0407、0404、040c、9999 の容量 0..128 を 30 回確認した。全長の A の出力を CP932 の文字単位に区切った予測と全件一致した。

日本語の画面の名前は、windows-2025 に日本語の言語パックを入れ (`Install-Language ja-JP`)、スレッドの画面の言語を日本語にして
(`SetThreadPreferredUILanguages`・`SetThreadUILanguage(0x0411)`) 65536 個の言語 ID の全部を測った。名前のある ID は英語の画面と同じ
937 個で、他は「ニュートラル言語」。名前と CP932 のバイトは crates/sake/src/win/kernel32/language/japanese.measured にあり、0411 と
0409 の長さは日本語版の Windows のゲストの答え (guest/verlang.ja-golden) と同じ。

## MoveFileExA・W の MOVEFILE_DELAY_UNTIL_REBOOT (guest/movedelay.golden、CI の windows-2025、2026-12-27)

- 管理者に上げていないプロセス (CI で管理者の組を外したトークンになりすまして測った) は、元の名前があれば、元や先の有無によらず FALSE と ERROR_ACCESS_DENIED (5)。ファイルは変えない。
- どちらのプロセスでも、COPY_ALLOWED か CREATE_HARDLINK を付けると FALSE と ERROR_INVALID_PARAMETER (87)。NULL か空の元と、空の先は ERROR_PATH_NOT_FOUND (3)。再起動の指定が無い旗 0 で先が NULL でも 3。
- 管理者に上げたプロセスは TRUE。`HKLM\SYSTEM\CurrentControlSet\Control\Session Manager` の REG_MULTI_SZ `PendingFileRenameOperations` に、元と先の二つの文字列を足す (`PendingFileRenameOperations2` は作らない)。
- 文字列は `*1\??\C:\…`。元は無ければ `*2`、先は親のディレクトリが無ければ `*2`。消す予定 (先が NULL) の先は空で、REPLACE_EXISTING の先は `*1!\??\…`。道筋は `.`・`..`・終わりの `\` を解いた絶対の道筋。
- 最後のエラーは 0。ただし無いファイルを消す予定は変えない。

## 鍵で断られた NtReadFile の IO_STATUS_BLOCK (ntio.golden、CI の windows-2025、2027-01-02)

- STATUS_FILE_LOCK_CONFLICT (0xC0000054) で戻る同期の読みは、IO_STATUS_BLOCK に状態と 0 を書くことも、何も書かないことも
  ある (同じ image で、記録を取ったときは書き、全件を分けて走らせた run では書かなかった)。失敗した呼び出しの
  IO_STATUS_BLOCK は当てにならないので、ゲストはどちらも同じ行にする。

## 指定の地域の並べ方 (guest/lcorder.golden、CI の Windows、2027-01-02)

- 入っている全ての地域・並べ方の指定・中立の地域について、BMP の一文字ずつと英字の二文字・三文字の組の
  LCMapStringW(LCMAP_SORTKEY) のキーを、不変の地域 (0x7F) と日本語の地域 (0x411) のキーと比べた。
  不変と全て同じ地域 131、ASCII と英字の組だけ同じ地域 106、日本語と同じは 0x411 と中立の 0x11、ASCII の組が違う地域 42。
  sake は初めの二つと日本語の地域を答え、他は止める (`compare/locale.rs` の表)。
- 0x411 と 0x7F で一文字のキーが違うのは 0x5C、U+2015、U+3192 からの囲み文字・単位の記号、漢字など。仮名と 、。「」 は同じ。
- 無い地域 (0x7777・0xFFFF・0x10411) は CompareStringA・W が 0、LCMapStringA が 0 で、ERROR_INVALID_PARAMETER。

## 名前で地域を渡す関数 (guest/locex.golden・x64locex.golden、CI の Windows、2027-01-02)

- EnumSystemLocalesW は旗 0・1・2・4 で A 版と同じ地域を呼び戻す。0x100 は ERROR_INVALID_FLAGS、NULL の呼び戻しは 87。
- IsValidLocaleName は空の名前・en_US・表に無い正しい形の名前 (xx-ZZ・zz) が TRUE、NULL・!x-sys-default-locale・english・
  末尾に空白のある名前が FALSE で、最後のエラーは変えない。
- CompareStringEx は名前の形でない名前と 0 でないハンドルが 87。予約の引数は見ない。
- GetDateFormatEx・GetTimeFormatEx は空の名前と表に無い正しい形の名前が不変の地域の書式。暦の名前に空の文字列を渡すと 87。

## 初期化ファイルの Unicode の関数と印 (guest/profilew.golden、CI の Windows、2027-01-02)

- 値の長さが `大きさ - 1` 以上なら ERROR_MORE_DATA (ちょうど入る値も。A 版も同じ)。一覧は並べた長さが `大きさ - 2`
  以下なら成功。
- GetPrivateProfileIntA・W は引用符で囲まれた数を引用符を外して読む。最初の節の前の行は読まず、書き換えでは残る。
- W 版の節と鍵の名前は、印の無いファイルではコードページの最も近い文字にしてから照合する (全角の A と Ā は A、仮名は ?)。
  書く値も同じ。見つからないときの既定の値は UTF-16 のまま返る。
- FF FE で始まるファイルは UTF-16LE で読み書きする。A 版の読みは最も近い文字 (無ければ ?) にする。印だけのファイルに
  書くと、印の後に CR LF を置いてから節を足す。節の無いファイルの節の一覧は長さ 0 で最後のエラー 0。
- UTF-8 の印はただのバイトで、1 行目の `[節]` は節にならない。
- FE FF で始まるファイルは UTF-16 として読まれない (節が無く、書くと後ろに ANSI で足される)。sake はこのファイルを
  扱わない使い方として止める。

## 国と表示言語、パッケージ、DEP、AppPolicy (guest/region.golden、CI の Windows、2027-01-02)

- GetUserGeoID: 国 (16) は 244、地域 (14) は 39070、種類 0 と 1 は -1。
- GetGeoInfo: 番号 0 と 99999 は 87、種類 0 と 19 は ERROR_INVALID_FLAGS、足りない大きさは 122 (A 版は入る所まで書く)。
  名前の文字列を最初に読み込んだ呼び出しは最後のエラーを 0 にする。
- 表示言語の一覧: 利用者と機械は UI の言語一つ。スレッドは置いた言語 (5 つまで) の後に UI の言語と中立の言語。置いた
  言語に UI の言語があれば中立の言語はその直後。0x10 は置いた言語のそれぞれに中立の言語を続け、0x40 は置いた言語だけ。
- GetTempPath2 は SYSTEM でないプロセスでは GetTempPath と同じ名前で、最後のエラーを 0 にする。
- パッケージに入っていないプロセスの GetCurrentPackageId・FullName は 15700 (長さの番地が NULL なら 87)。
- NX_COMPAT の印のある 32 ビットのプロセスの DEP は旗 3 で恒久。SetProcessDEPPolicy は 0・1・3 が 5、2 と 0x80 が 87。
- AppPolicy の窓の型は 2 (ClassicDesktop)、開発者の診断は 1 (ShowUI)。

## プロセスと機械を調べる関数 (guest/procinfo.golden)

- ワーキングセットの大きさは始め 0x32000 と 0x159000。置くときはそれぞれをページに切り下げて 20 ページ (0x14000) 以上にする。
  最大の -1 はそのまま残り、両方 -1 は何も変えずに成功する。0 と、切り下げた最小が最大を超える組は ERROR_INVALID_PARAMETER。
- 問うのは PROCESS_QUERY_INFORMATION か LIMITED、置くのは PROCESS_SET_QUOTA、道筋は問うのと同じ、デバッガの有無は
  PROCESS_QUERY_INFORMATION が要る。無ければ ERROR_ACCESS_DENIED。
- GetThreadUILanguage はスレッドに置いた一覧の最初の言語、無ければ UI の言語。SetThreadLocale では変わらない。
- QueryFullProcessImageName は、大きさが道筋の長さ以下なら何も書かず ERROR_INSUFFICIENT_BUFFER。旗 1 は `\Device\` の形。
- 版の比べの条件 0 は、major・minor・サービスパックの major では等しいかを比べ、ビルド番号とプラットフォームでは成り立たない。
  A と W は同じ答えで、A は構造の大きさの欄を見ない。

## 数と通貨の書式 (guest/numfmt.golden)

- 値は `-`、数字、`.`、数字の順で、どれも省ける。空や `-`、`.` だけは 0。ほかの文字は ERROR_INVALID_PARAMETER。
- 小数は桁数へ四捨五入し、丸めて 0 なら符号を付けない。
- `Grouping` は上の位の桁から組の大きさを並べた値で、最後が 0 なら最後の組を繰り返さない (100 は「123456,,7」)。
- 表に無い正しい形の地域名は不変の地域の書式。名前の形でないものと番号の表に無い地域は ERROR_INVALID_PARAMETER。
- A 版は地域の ANSI コードページで書き (ja-JP の ¥ は 0x5C)、足りなければ入る分を書いて ERROR_INSUFFICIENT_BUFFER。

## コンソールの題名とサイクル数 (guest/contitle.c)

- 題名はコンソールの物で、新しいコンソールの題名は実行ファイルのパス。コンソールの無いプロセスは取得も設定も ERROR_INVALID_HANDLE。
- A の関数は入力のコードページで変換する (出力のコードページは使わない)。
- `GetConsoleTitleW` は入るだけの単位と終わりの 0 を書いて題名の全体の長さを返す。大きさが 0 なら何も書かず 0。大きさのある NULL は ERROR_NOACCESS。
- `GetConsoleTitleA` は全部入らなければ 0 を一つ書いて 0。丁度なら終わりの 0 を付けずに書く。題名が空なら何も書かない。
- `SetConsoleTitle` の NULL は FALSE と ERROR_INVALID_ACCESS (12)。長さ 69999 の題名も受ける。成功は最後のエラーを変えない。
- `QueryProcessCycleTime` は `SET_INFORMATION` だけのハンドルを ERROR_ACCESS_DENIED にする。NULL の出力先はアクセス違反。
- `GetSystemTimeAdjustment` の間隔は 156250 で、調整は間隔の近く。

## コンソールの入力と付け外し (guest/concalls.c)

- コンソールでないハンドルへの `ReadConsoleInput` は `ReadConsole` と同じ断り方で、`PeekConsoleInput`・`WriteConsoleInput`・`FillConsoleOutput*`・カーソルの関数は ERROR_INVALID_HANDLE。
- 断っても、読みと覗きは読んだ数に 0 を書き、`FillConsoleOutput*` は書いた数に長さ (NULL のハンドルは 0) を書く。
- `AllocConsole` は付いていれば ERROR_ACCESS_DENIED。新しいコンソールの題名は実行ファイルのパスで、成功の最後のエラーは ERROR_SEM_NOT_FOUND。
- `FreeConsole` はいつも TRUE で、外したときだけ最後のエラーが ERROR_INVALID_HANDLE。
- `AttachConsole` は付いていれば ERROR_ACCESS_DENIED、コンソールの無いプロセスは ERROR_INVALID_HANDLE、無いプロセスは ERROR_INVALID_PARAMETER。
- 付け外しでパイプの標準ハンドルは変わらない。

## WOW64・ヒープの問い・再起動の登録などの小さな問い合わせ (guest/miscq.c)

- `Wow64DisableWow64FsRedirection` はスレッドごとに止めたかを覚え、前の状態を書く。NULL の出力先は ERROR_NOACCESS。成功は最後のエラーを変えない。
- `HeapQueryInformation` の HeapCompatibilityInformation は、プロセスのヒープが 2、作ったヒープが 0。短い入れ物は要る長さ 4 を書いて ERROR_INSUFFICIENT_BUFFER。
- `HeapSetInformation` の低断片化は、固定の大きさのヒープと `HEAP_NO_SERIALIZE` のヒープが ERROR_INVALID_PARAMETER。
- 再起動の登録が無いと `GetApplicationRestartSettings` は E_NOT_FOUND (0x80070490)。入れ物が NULL なら大きさと旗だけを書き、足りなければ先頭に 0 を書いて 0x8007007A。登録の成功は最後のエラーを 0 にする。
- `GetComputerNameExA` の DnsDomain と PhysicalDnsDomain は空の名前。Physical でない形の成功は最後のエラーが ERROR_ENVVAR_NOT_FOUND。
- パッケージでないプロセスの `GetCurrentPackageFamilyName` は APPMODEL_ERROR_NO_PACKAGE。
- `RaiseFailFastException` の終了コードは記録の例外コードで、記録が NULL なら 0xC0000602。
