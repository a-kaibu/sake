
## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。
