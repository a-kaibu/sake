# ole32 の実機の測定

## OLE の初期化 (oleinit.golden、808)

- OleInitialize(NULL) は COM の初期化の回数を CoInitialize(NULL) と同じく足す: 初めては S_OK と最後のエラー 0、二度目は S_FALSE で
  最後のエラーを変えない。OLE の初期化の後の CoInitialize(NULL) も S_FALSE で変えない
- OleUninitialize は COM の回数も減らす: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND (0x7E)、他の回と、
  初期化していないスレッドの呼び出しは最後のエラーを変えない
- FindWindowExA(HWND_MESSAGE, ..) は他のプロセスのメッセージだけの窓 (OleMainThreadWndClass・CLIPBRDWNDCLASS) も見つけるので、
  OLE の窓の有る無しはゲストの出力に使えない (初期化の前から found)

## スレッドの種類 (guest/winrtinit.golden、808)

- CoInitializeEx と RoInitialize は同じ回数を数える。同じ種類なら S_FALSE、違う種類は RPC_E_CHANGED_MODE (0x80010106) で数えない。
- RoInitialize の 0 は一本、1 は複数。他の値は初期化していないスレッドで E_INVALIDARG。
- 余分な CoUninitialize・RoUninitialize は何もしない。
