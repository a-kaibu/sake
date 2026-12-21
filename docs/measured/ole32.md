# ole32 の実機の測定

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
