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
- サーバの DLL を載せた後の最後の CoUninitialize は最後のエラーを 0 にする (載せていなければ 0x7E、coinit.golden)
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

## 文字列からクラスを引く CLSIDFromString (clsidprog・clsidole.golden、808、2026-12-21、体験版 2061)

- NULL は 0 の GUID を書いて S_OK。空の文字列は何も書かず CO_E_CLASSSTRING (0x800401F3)
- `{` で始まる文字列は部品ごとに出力先へ書く。Data1 は桁の途中で止まっても、そこまでの値を書く (`{8856G…` は 0x00008856、`{` だけは
  0)。Data2・Data3 と 8 つのバイトは、桁が揃い、直後に要る `-` もあるときだけ書く。閉じる `}` と文字列の終わりは最後に確かめるので、
  そこだけ違う文字列は 16 バイトを全て書いて CO_E_CLASSSTRING。登録に無い GUID も S_OK
- 他は ProgID。大文字と小文字を区別しない。Shell.Explorer は Shell.Explorer.2 (8856F961-…) と同じ。無い ProgID・終わりに空白のある
  ProgID・波括弧の無い GUID は 0 の GUID を書いて CO_E_CLASSSTRING (golden には入れていない。sake は測っていない ProgID を止める)
- 最後のエラーは、プロセスで最初に ProgID を引いたときだけ ERROR_NO_TOKEN (0x3F0)。OLE を初期化しているかによらず、二度目からは変えない
