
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
