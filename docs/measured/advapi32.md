
## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。

## 利用者の名前 (GetUserNameA、guest/username.golden、808、2026-12-21、体験版 0b71)

- 成功すると大きさへ終わりの 0 を含む長さを書き、最後のエラーを変えない。ちょうどの大きさで成功する。
- 足りなければ (NULL の入れ物の大きさ 0 も) FALSE と ERROR_INSUFFICIENT_BUFFER で、入れ物には触れず、大きさへは要る長さの倍 (UTF-16 のバイト数) を書く。
