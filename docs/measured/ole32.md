# ole32 の実機の測定

## CoCreateInstance (comdsound.golden、808、体験版 7766)

- COM を初期化していないスレッドは、登録の無いクラスでも CO_E_NOTINITIALIZED。プロセスで最初の呼び出しは最後のエラーを 0 にし、
  二度目からと CoUninitialize の後は変えない
- CLSID_DirectSound (47d4d946) は IID_IDirectSound と IID_IUnknown、CLSID_DirectSound8 (3901cc3f) は IID_IDirectSound8 と
  IID_IDirectSound を答える。CLSID_DirectSound の IID_IDirectSound8 は E_NOINTERFACE
- 文脈 0・2 (CLSCTX_INPROC_HANDLER) は REGDB_E_CLASSNOTREG と最後のエラー 0x36B7、4 (CLSCTX_LOCAL_SERVER) は
  REGDB_E_CLASSNOTREG と 0x57。1 と 0x17 は作る
- 集約は CLASS_E_NOAGGREGATION、出力先の NULL は E_INVALIDARG (最後のエラーは変えない)。他の失敗は出力先を NULL にする
- 初期化したスレッドの答えの後の最後のエラーは成功でも 0x36B7 (ERROR_SXS_KEY_NOT_FOUND)。初期化の後の最初の成功だけは実行ごとに
  0 と 0x36B7 のどちらにもなる (探りでは書かない)。sake は 0x36B7
- 登録の無いクラスは REGDB_E_CLASSNOTREG。どのクラスが登録されているかは機械で違うので、sake の表に無いクラスは止まる
- 最後の CoUninitialize は、クラスのサーバを降ろした後に oleaut32 が読み込まれていれば最後のエラーを 0 に、無ければ 0x7E にする
  (coinit・comdsound・wicloaded・wicturns.golden)
- CoTaskMemAlloc・CoTaskMemFree (NULL も) は最後のエラーを変えない

## CoCreateInstance のフィルタグラフ (comgraph.golden、808、体験版 0b71)

- CLSID_FilterGraph (e436ebb3) は IGraphBuilder・IFilterGraph・IMediaControl・IUnknown を答え、IDirectSound は E_NOINTERFACE。IGraphBuilder と IFilterGraph は同じポインタ、他は別のポインタで、参照の数は一つ。
- 成功の後の最後のエラーは、quartz.dll を初めて載せる呼び出しだけ、DLL を探した跡の 0x36B7 が残ることがある (実行のたびに違う)。他は 0。E_NOINTERFACE の後も 0。
- 最後の Release は最後のエラーを 0 にする。照会と他の Release は変えない。

## GUID の文字列と割り当て器の伸縮 (guidtext.golden、CI の windows-2025、2026-12-22、masu の移植)

- StringFromGUID2 は大文字の `{8-4-4-4-12}` と終わりの 0 を書いて 39。入れ物の大きさは符号のある字の数で、39 より小さければ (38・1・0・負) 何も書かず 0
- StringFromCLSID・StringFromIID は 78 バイトのブロック (IMalloc::GetSize が 0x4E)
- IIDFromString は 38 字でなければ E_INVALIDARG (終わりの空白も)、38 字で `{` で始まらなければ CO_E_IIDSTRING (0x800401F4)、どちらも何も書かない。
  他の書く分は CLSIDFromString と同じで、失敗の番号だけが違う。NULL は 0 の GUID と S_OK
- ここまでのどれも最後のエラーを変えない (COM を初期化していなくても働く)
- CoTaskMemRealloc と IMalloc::Realloc は同じ: ブロックを 0 バイトにすると解放して NULL (最後のエラーは変えない)、NULL の 0 バイトは大きさ 0 のブロック。
  大きすぎれば NULL と ERROR_NOT_ENOUGH_MEMORY で、前のブロックは残る。CoTaskMemAlloc・IMalloc::Alloc も取れなければ NULL と ERROR_NOT_ENOUGH_MEMORY

## HGLOBAL の上の流れ (olestream・olepicpos.golden、windows-2025、2026-12-22)

- 流れは作ったときの GlobalSize を大きさとして覚える。ゲストが後で HGLOBAL を大きくしても流れの大きさは変わらない。小さくすると Windows は
  ブロックの外を読むので、sake は止まる
- NULL の HGLOBAL は GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, 0) と同じ (GlobalFlags 0x6000)。固定のブロックも使え、伸びると手が変わる
- 終わりを越える書き込みは HGLOBAL を書いた後の終わりにちょうど合わせる (1 バイトずつ書けば毎回 GlobalReAlloc)。間は 0。0 バイトの書き込みも、
  位置が終わりより先なら位置まで伸ばす。SetSize(0) のブロックは 1 バイト
- 中身に触れる関数は GlobalLock と GlobalUnlock で挟む: 鍵の無い動かせるブロックなら最後のエラーが 0 になる。0 バイトの読み書き・固定の
  ブロック・ゲストが鍵を掛けているブロックでは変わらない
- Seek は移動量の上の語を見ない。先頭からは 0x7FFFFFFF まで、位置と終わりからは符号付きで、2^32 を越えるか 0 を下回れば STG_E_SEEKERROR
  (今の位置は書く)
- 同じ流れへの CopyTo は、先に書いて位置が進み、その後でさらに読んだ分だけ進む。位置が終わりより先の CopyTo は STG_E_SEEKERROR
- Clone は中身と fDeleteOnRelease を分け合い、位置だけが別。最後の一つが消えたときに解放し、解放しなくても最後のエラーを 0 にする
- OleLoadPicture は流れの位置から終わりまでを読み、JPEG の後ろの余りも含めて位置を終わりへ進める

## OLE の初期化 (oleinit.golden、808)

- OleInitialize(NULL) は COM の初期化の回数を CoInitialize(NULL) と同じく足す: 初めては S_OK と最後のエラー 0、二度目は S_FALSE で
  最後のエラーを変えない。OLE の初期化の後の CoInitialize(NULL) も S_FALSE で変えない
- OleUninitialize は COM の回数も減らす: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND (0x7E)、他の回と、
  初期化していないスレッドの呼び出しは最後のエラーを変えない
- FindWindowExA(HWND_MESSAGE, ..) は他のプロセスのメッセージだけの窓 (OleMainThreadWndClass・CLIPBRDWNDCLASS) も見つけるので、
  OLE の窓の有る無しはゲストの出力に使えない (初期化の前から found)

## PROPVARIANT の後始末 (guest/propclear.golden、808、2026-12-22、3 回同じ、体験版 35b2)

- PropVariantClear は型の持つブロック (VT_LPSTR・VT_LPWSTR・VT_CLSID は初めの語、VT_BLOB は二番目の語) を返し、予約の語も値も含む 16 バイトを全て 0 にして S_OK。17 バイト目からは変えない。
- 何も持たない型 (VT_EMPTY・VT_NULL・数・VT_FILETIME) も、持つブロックが NULL の型も同じ。NULL の PROPVARIANT は S_OK。最後のエラーは変えない。
- 知らない型 (0x3F・0xFFE) は 16 バイトを 0 にして STG_E_INVALIDPARAMETER (0x80030057)。最後のエラーは初めの一度だけ 0xCB になり、それが型によるのか最初の失敗だけなのかを分けていないので、sake は知らない型を止める。

## PropVariantClear (guest/wasapidev.golden、808、2026-12-22、体験版 35b2)

- VT_LPWSTR の文字列は CoTaskMemFree と同じく返し、16 バイトを全て 0 にして S_OK。最後のエラーは変えない。

## WMI (wmi.golden・wmimods.golden、808、2026-12-22、体験版 35b2)

- 場所を探す物 (CLSID_WbemLocator) は文脈 1 と 0x17 で作れ、作るごとに新しい。IWbemLocator と IUnknown は同じポインタ。
- 初期化の後の最初の成功の最後のエラーは、作ったばかりの実行ファイルを初めて動かしたときだけ 0x36B7、二度目からは 0x7F。その後の成功は 0x36B7。
  sake の機械ではどの実行ファイルも初めてなので 0x36B7。
- ConnectServer は `\\.\root\cimv2` も `root\cimv2` も `ROOT\CIMV2` も S_OK で最後のエラー 0、つなぐごとに新しい接続。
- CoSetProxyBlanket(接続, 10, 0, NULL, 3, 3, NULL, 0) は S_OK で、何度でも最後のエラーは ERROR_NO_TOKEN (0x3F0)。
- 接続と列挙は代理で、IUnknown は別のポインタになる。インスタンス (IWbemClassObject) の IUnknown は同じポインタ。どれも WMI の他の
  インターフェイスには E_NOINTERFACE と NULL。AddRef・Release・QueryInterface は最後のエラーを変えない。
- CreateInstanceEnum は旗 0 でも 0x30 でも S_OK で最後のエラー 0。クラスと項目の名前は大文字と小文字を区別しない。
- Next(-1, 1) はプロセスで最初のインスタンスのときだけ最後のエラーを 0x36B7 にし、二つ目からは変えない。終わりは WBEM_S_FALSE (1) と数 0 で、
  インスタンスの出力先には書かない。
- Get は 16 バイトの VARIANT を全て書く (VT_BSTR、残りの欄は 0)。最後のエラーは 0。
- 読み込む DLL: 場所を探す物を作ると clbcatq・wbemcomn・wbemprox、つなぐと amsi・fastprox・wbemsvc。他の段では増えない。最後の CoUninitialize は
  fastprox・wbemcomn・wbemprox・wbemsvc を降ろし、amsi と clbcatq は残す。
- 接続は AMSI を用意し、登録されたマルウェア対策の提供者を読み込む。提供者は機械ごとに違う (測った機械では提供者とともに
  advapi32・sechost・profapi・userenv・version が増えた)。sake の機械には登録されていない。
- 項目の値は機械ごとに違うので測った値を書かない。sake の機械の値は crates/sake/src/win/ole32/wmi/machine.rs。

## クラスを作った後の DLL (commods.golden、808、2026-12-22、体験版 a3fd)

- DirectSound と DirectSound8 は dsound と、それと一緒に読み込まれる DLL を載せ、最後の CoUninitialize の後も残る。
- FilterGraph は quartz と、それと一緒に読み込まれる DLL と、msctf を載せる。最後の CoUninitialize から戻った後に別のスレッドが quartz・
  mfperfhelper・winmm・ws2_32・shlwapi・shcore・advapi32 を降ろすので、直後の集まりは見る時で変わる (golden には書かない)。

## スレッドの種類 (guest/winrtinit.golden、808)

- CoInitializeEx と RoInitialize は同じ回数を数える。同じ種類なら S_FALSE、違う種類は RPC_E_CHANGED_MODE (0x80010106) で数えない。
- RoInitialize の 0 は一本、1 は複数。他の値は初期化していないスレッドで E_INVALIDARG。
- 余分な CoUninitialize・RoUninitialize は何もしない。

## タスクバーの一覧 ITaskbarList3 (guest/taskbar.golden、2026-12-22、808、体験版 c02c)

- COM を初期化していないスレッドの CoCreateInstance は CO_E_NOTINITIALIZED (0x800401F0) で、出力先に NULL を書く。
- オブジェクトは IUnknown・ITaskbarList・ITaskbarList2・ITaskbarList3・ITaskbarList4 に答え、IGraphBuilder には E_NOINTERFACE と NULL。
- HrInit は何度でも S_OK。SetProgressValue と SetProgressState は、HrInit の前でも、どのウィンドウ (在るもの、NULL、無いハンドル) でも、量が全体を超えても S_OK。
- どのメソッドも最後のエラーを変えない。

## 文字列からクラスを引く CLSIDFromString (clsidprog・clsidole.golden、808、2026-12-21、体験版 2061)

- NULL は 0 の GUID を書いて S_OK。空の文字列は何も書かず CO_E_CLASSSTRING (0x800401F3)
- `{` で始まる文字列は部品ごとに出力先へ書く。Data1 は桁の途中で止まっても、そこまでの値を書く (`{8856G…` は 0x00008856、`{` だけは
  0)。Data2・Data3 と 8 つのバイトは、桁が揃い、直後に要る `-` もあるときだけ書く。閉じる `}` と文字列の終わりは最後に確かめるので、
  そこだけ違う文字列は 16 バイトを全て書いて CO_E_CLASSSTRING。登録に無い GUID も S_OK
- 他は ProgID。大文字と小文字を区別しない。Shell.Explorer は Shell.Explorer.2 (8856F961-…) と同じ。無い ProgID・終わりに空白のある
  ProgID・波括弧の無い GUID は 0 の GUID を書いて CO_E_CLASSSTRING (golden には入れていない。sake は測っていない ProgID を止める)
- 最後のエラーは、プロセスで最初に ProgID を引いたときだけ ERROR_NO_TOKEN (0x3F0)。OLE を初期化しているかによらず、二度目からは変えない

## 最後の CoUninitialize の最後のエラー (comlast.golden、windows-2025)

- oleaut32.dll を読み込んでいなければ ERROR_MOD_NOT_FOUND (0x7E)、読み込んでいれば 0。読み込んでいる間に一度でも終わらせれば、oleaut32.dll を放した後も 0。

## インターフェイスの受け渡し (comarshal.golden、CI の windows-2025、2026-12-27)

- 進程内の受け渡し (文脈 0・1・3) は流れに 68 バイトの標準の OBJREF を書く。文脈 5 は番地の列の前の 64 バイトを書いて E_UNEXPECTED。
- 同じアパートメントの取り出しは元のポインタを返す。別の STA のスレッドは代理になる (呼ぶ側がメッセージを回さないと終わらない)。
- 参照は、オブジェクトごとに IUnknown で一つ、IUnknown でない口ごとに二つを持つ。回数は旗によらず受け渡しのたびに一つ増え、普通の旗の取り出しと CoReleaseMarshalData で一つ減る (表の旗の取り出しは減らさない)。0 になれば全て返し、後の取り出しは CO_E_OBJNOTCONNECTED、CoReleaseMarshalData は S_OK。
- 代理の登録が無い IID は REGDB_E_IIDNOTREG。口を持たないオブジェクトは E_NOINTERFACE が先。
