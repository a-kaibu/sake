
## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。

## 暗号のサービスの MD5 (guest/cryptmd5.golden、808、2026-12-21、体験版 9e38)

- CryptAcquireContextW(NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) は成功すると最後のエラーを 0 にする。CryptCreateHash はプロセスの最初の成功だけが 0 にし、他の関数は成功すると変えない。
- CryptGetHashParam は要る大きさを必ず `*size` に書く (足りずに ERROR_MORE_DATA で失敗しても)。受け取り先が NULL か足りないときは値を取り出したことにならず、続けてデータを足せる。値を取り出すと CryptHashData は NTE_BAD_HASH_STATE で失敗するが、大きさ 0 は成功する。値は何度でも同じ。
- NULL のハンドルは、どの関数も ERROR_INVALID_PARAMETER。

## 利用者の名前 (GetUserNameA、guest/username.golden、808、2026-12-21、体験版 0b71)

- 成功すると大きさへ終わりの 0 を含む長さを書き、最後のエラーを変えない。ちょうどの大きさで成功する。
- 足りなければ (NULL の入れ物の大きさ 0 も) FALSE と ERROR_INSUFFICIENT_BUFFER で、入れ物には触れず、大きさへは要る長さの倍 (UTF-16 のバイト数) を書く。
