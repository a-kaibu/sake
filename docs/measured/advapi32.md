## AllocateAndInitializeSid・CheckTokenMembership・FreeSid (guest/sidcheck.golden、808、2026-12-21、体験版 c02c)

- 808 の利用者は管理者の組にいるが、管理者に上げていないトークン (中の整合性、Administrators は拒むためだけの組) で測った。
- AllocateAndInitializeSid(SECURITY_NT_AUTHORITY, 2, 32, 別名): TRUE、最後のエラーを変えない。SID は 01 02 00 00 00 00 00 05、20 00 00 00、別名 (little endian)。
- 部分の数 0: TRUE で SID を書く。数 9: FALSE、ERROR_INVALID_SID (1337)、出力先を書かない。
- CheckTokenMembership(NULL, ...): TRUE で最後のエラーを変えない。Administrators (544) 0、Users (545) 1、Power Users (547) 0。
- FreeSid: NULL を返し、最後のエラーを変えない。3 回とも同じ (sha256 A6DB7526…、1262 バイト)。
- CI の windows-2025 は管理者に上げたトークンで動くので Administrators が 1 になる (windows-2025 の差分)。

## CPU の説明のキー (cpukey)

- HKEY_LOCAL_MACHINE の HARDWARE\DESCRIPTION\System\CentralProcessor\0 は読むために開け、VendorIdentifier と ProcessorNameString は CPUID の答えと一致する。

## OpenProcessToken・GetTokenInformation (guest/token.golden、808、2026-12-21、3 回同じ、体験版 c02c)

- 808 の普段の起動 (管理者に上げていない UAC の分けたトークン): TokenElevationType は 3 (Limited)、TokenElevation は 0。成り立てば最後のエラーは変えない。
- GetTokenInformation の大きさが 3、NULL で 0 は値を書かずに書いた大きさ 4 と FALSE・ERROR_INSUFFICIENT_BUFFER (0x7A)。大きさ 8 は成功して書いた大きさ 4。閉じたハンドルは値も書いた大きさも書かずに ERROR_INVALID_HANDLE。
- OpenProcessToken(NULL) は受け取り先に 0 を書いて FALSE と ERROR_INVALID_HANDLE。CloseHandle(トークン) は TRUE で最後のエラーを変えない。
- CI の Windows は管理者に上げたトークンで動くので値が違いうる (scripts/ci/windows-2025/token.diff)。
- runas の子も CI の Windows では管理者に上げたトークンのまま (種類 1・昇格 1) で、普通の子も同じ (scripts/ci/windows-2025/runas.diff)。

## UTF-16 の関数と権利 (guest/regw.golden、808)

- W の関数は A と同じキーと値の表を見る。REG_SZ は書いたバイトのまま持ち、読むときは終わりの 0 を足した大きさを答える。0 で終わらない値が
  ちょうど入る入れ物でも、W は ERROR_MORE_DATA (234)。
- KEY_SET_VALUE の無いハンドルへの RegSetValueExW は ERROR_ACCESS_DENIED (5)。
- RegCreateKeyW の空の名前は渡したキーを開く。RegOpenKeyExW の NULL と空の名前も、開いたキーでも予め決まったキーでも、そのキーを開く。
- 値の名前もキーの名前も大文字と小文字を区別しない。どの関数も最後のエラーを変えない。

## Windows\CurrentVersion の値と WOW64 の見え方 (guest/wincurver.golden、CI の Windows、2026-12-21、3 回同じ、体験版 c02c)

- HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion の値は、32 ビットの見え方も 64 ビットの見え方 (KEY_WOW64_64KEY) も 11 個で、並びと Program Files のパスが違う。KEY_WOW64_32KEY は既定と同じ。
- DevicePath・MediaPathUnexpanded・ProgramFilesPath は REG_EXPAND_SZ で、RegQueryValueExA は展開しない。
- 無い値を受け取り先 NULL で尋ねると種類も大きさも 0 になる。受け取り先があれば大きさは変わらない。
- Windows NT\CurrentVersion の RegisteredOwner と RegisteredOrganization は、どちらの見え方にも無い (ERROR_FILE_NOT_FOUND)。
- KEY_WOW64_64KEY と KEY_WOW64_32KEY の両方は ERROR_INVALID_PARAMETER (0x57) で、受け取り先は NULL。関数の値で返すだけで、最後のエラーはどれも変えない。

## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。

## 利用者の名前 (GetUserNameA、guest/username.golden、808、2026-12-21、体験版 0b71)

- 成功すると大きさへ終わりの 0 を含む長さを書き、最後のエラーを変えない。ちょうどの大きさで成功する。
- 足りなければ (NULL の入れ物の大きさ 0 も) FALSE と ERROR_INSUFFICIENT_BUFFER で、入れ物には触れず、大きさへは要る長さの倍 (UTF-16 のバイト数) を書く。

## 整合性の水準と GetSidSubAuthority (guest/tokenlevel.golden、808、2026-12-21、2 回同じ、体験版 35b2)

- 管理者に上げていないトークンの TokenIntegrityLevel は S-1-16-0x2000 (中)、属性は 0x60。要る大きさは 20 で、足りなければ何も書かずに ERROR_INSUFFICIENT_BUFFER (0x7A)。
- SID は置き場の 8 バイト先 (TOKEN_MANDATORY_LABEL の直後) に置かれ、20 バイトより後ろは変わらない。
- 閉じたハンドルは ERROR_INVALID_HANDLE で、書いた大きさが 0xFFFFFFF8 になる (昇格の種類では変わらない)。
- GetSidSubAuthority は 8 + 4 × 番号の番地を返すだけで、番号も SID も確かめない。最後のエラーは 0 になる。

## 暗号のサービスの MD5 (guest/cryptmd5.golden、808、2026-12-21、体験版 9e38)

- CryptAcquireContextW(NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) は成功すると最後のエラーを 0 にする。CryptCreateHash はプロセスの最初の成功だけが 0 にし、他の関数は成功すると変えない。
- CryptGetHashParam は要る大きさを必ず `*size` に書く (足りずに ERROR_MORE_DATA で失敗しても)。受け取り先が NULL か足りないときは値を取り出したことにならず、続けてデータを足せる。値を取り出すと CryptHashData は NTE_BAD_HASH_STATE で失敗するが、大きさ 0 は成功する。値は何度でも同じ。
- NULL のハンドルは、どの関数も ERROR_INVALID_PARAMETER。

## 暗号のサービスの SHA-1・乱数・無い提供者 (guest/crypta.golden・guest/cryptw.golden、808、2026-12-22、3 回同じ、体験版 35b2)

- CALG_SHA1 は CALG_MD5 と同じ振る舞いで、HP_HASHSIZE は 20。
- CryptAcquireContextW は、旗 0xF0000001 だけが受け取り先に 0 を書く (NTE_BAD_FLAGS)。他の失敗は受け取り先を変えない: 種類 0 と 1000 は NTE_BAD_PROV_TYPE、名前の無い種類 22 は NTE_PROV_TYPE_NOT_DEF、`Intel Hardware Cryptographic Service Provider` (種類 22) と無い名前 (種類 1) は NTE_KEYSET_NOT_DEF。
- CryptReleaseContext の旗 1 は NTE_BAD_FLAGS で FALSE だが、提供者は閉じている (次の解放は ERROR_INVALID_PARAMETER)。
- CryptGenRandom は長さ 0 でも TRUE。最後のエラーは変えない。NULL の提供者は ERROR_INVALID_PARAMETER。
- 提供者を取ると bcryptprimitives・cryptbase・cryptsp・rsaenh が読み込まれる。

## 管理者に上げたプロセスのトークン (guest/runas.golden、808、2026-12-21)

- ShellExecuteExA の動詞 runas で起こし、UAC の確認で「はい」を押した子: TokenElevationType は 2 (Full)、TokenElevation は 1、CheckTokenMembership(NULL, 組み込みの Administrators) は 1。sake は runas の子をこのトークンにする (確認は「はい」とする)。
- 同じ実行ファイルを動詞 NULL で起こした子は普段のトークン (3・0・0)。
