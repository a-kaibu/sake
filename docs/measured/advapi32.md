
## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。

## UTF-16 の関数と権利 (guest/regw.golden、808)

- W の関数は A と同じキーと値の表を見る。REG_SZ は書いたバイトのまま持ち、読むときは終わりの 0 を足した大きさを答える。0 で終わらない値が
  ちょうど入る入れ物でも、W は ERROR_MORE_DATA (234)。
- KEY_SET_VALUE の無いハンドルへの RegSetValueExW は ERROR_ACCESS_DENIED (5)。
- RegCreateKeyW の空の名前は渡したキーを開く。RegOpenKeyExW の NULL と空の名前も、開いたキーでも予め決まったキーでも、そのキーを開く。
- 値の名前もキーの名前も大文字と小文字を区別しない。どの関数も最後のエラーを変えない。

## 利用者の名前 (GetUserNameA、guest/username.golden、808、2026-12-21、体験版 0b71)

- 成功すると大きさへ終わりの 0 を含む長さを書き、最後のエラーを変えない。ちょうどの大きさで成功する。
- 足りなければ (NULL の入れ物の大きさ 0 も) FALSE と ERROR_INSUFFICIENT_BUFFER で、入れ物には触れず、大きさへは要る長さの倍 (UTF-16 のバイト数) を書く。
