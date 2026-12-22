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

## OLE の初期化 (oleinit.golden、808)

- OleInitialize(NULL) は COM の初期化の回数を CoInitialize(NULL) と同じく足す: 初めては S_OK と最後のエラー 0、二度目は S_FALSE で
  最後のエラーを変えない。OLE の初期化の後の CoInitialize(NULL) も S_FALSE で変えない
- OleUninitialize は COM の回数も減らす: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND (0x7E)、他の回と、
  初期化していないスレッドの呼び出しは最後のエラーを変えない
- FindWindowExA(HWND_MESSAGE, ..) は他のプロセスのメッセージだけの窓 (OleMainThreadWndClass・CLIPBRDWNDCLASS) も見つけるので、
  OLE の窓の有る無しはゲストの出力に使えない (初期化の前から found)
