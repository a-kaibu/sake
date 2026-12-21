
## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。

## AllocateAndInitializeSid・CheckTokenMembership・FreeSid (guest/sidcheck.golden、808、2026-12-21、体験版 c02c)

- 808 の利用者は管理者の組にいるが、管理者に上げていないトークン (中の整合性、Administrators は拒むためだけの組) で測った。
- AllocateAndInitializeSid(SECURITY_NT_AUTHORITY, 2, 32, 別名): TRUE、最後のエラーを変えない。SID は 01 02 00 00 00 00 00 05、20 00 00 00、別名 (little endian)。
- 部分の数 0: TRUE で SID を書く。数 9: FALSE、ERROR_INVALID_SID (1337)、出力先を書かない。
- CheckTokenMembership(NULL, ...): TRUE で最後のエラーを変えない。Administrators (544) 0、Users (545) 1、Power Users (547) 0。
- FreeSid: NULL を返し、最後のエラーを変えない。3 回とも同じ (sha256 A6DB7526…、1262 バイト)。
- CI の windows-2025 は管理者に上げたトークンで動くので Administrators が 1 になる (windows-2025 の差分)。

## OpenProcessToken・GetTokenInformation (guest/token.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- 808 の普段の起動 (管理者に上げていない UAC の分けたトークン): TokenElevationType は 3 (Limited)、TokenElevation は 0。成り立てば最後のエラーは変えない。
- GetTokenInformation の大きさが 3、NULL で 0 は値を書かずに書いた大きさ 4 と FALSE・ERROR_INSUFFICIENT_BUFFER (0x7A)。大きさ 8 は成功して書いた大きさ 4。閉じたハンドルは値も書いた大きさも書かずに ERROR_INVALID_HANDLE。
- OpenProcessToken(NULL) は受け取り先に 0 を書いて FALSE と ERROR_INVALID_HANDLE。CloseHandle(トークン) は TRUE で最後のエラーを変えない。
- CI の Windows は管理者に上げたトークンで動くので値が違いうる (scripts/ci/windows-2025/token.diff)。
- runas の子も CI の Windows では管理者に上げたトークンのまま (種類 1・昇格 1) で、普通の子も同じ (scripts/ci/windows-2025/runas.diff)。

## 管理者に上げたプロセスのトークン (guest/runas.golden、808、2026-12-21)

- ShellExecuteExA の動詞 runas で起こし、UAC の確認で「はい」を押した子: TokenElevationType は 2 (Full)、TokenElevation は 1、CheckTokenMembership(NULL, 組み込みの Administrators) は 1。sake は runas の子をこのトークンにする (確認は「はい」とする)。
- 同じ実行ファイルを動詞 NULL で起こした子は普段のトークン (3・0・0)。
