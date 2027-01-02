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
- CI の Windows は管理者に上げたトークンで動くので値が違いうる (guest/windows-2025/token.diff)。
- runas の子も CI の Windows では管理者に上げたトークンのまま (種類 1・昇格 1) で、普通の子も同じ (guest/windows-2025/runas.diff)。

## SID の API (guest/sids.golden・sidtext.golden・rawptr.golden、CI の Windows、2026-12-22)

- IsValidSid は版の下の 4 ビットが 1 で部分が 15 個までかだけを見る。CopySid・EqualSid・GetLengthSid は正しいかを見ない。EqualSid・GetLengthSid・IsWellKnownSid と番地を返す三つは成り立つと最後のエラーを 0 にし、他は変えない。
- GetSidSubAuthority は部分の数を超える番号も断らずに番地 + 8 + 4 × 番号を返す。GetSidLengthRequired は数を BYTE で読み、上限を見ない。
- 触れる順: InitializeSid と CreateWellKnownSid は部分の数 (+1) から書き、CopySid と GetLengthSid は部分の数から読む。EqualSid は頭 (+0) から読む。CreateWellKnownSid は要る大きさを SID より先に書く。
- 文字への変換は権限が 32 ビットを超えれば 0x の 16 進。文字からの変換は、読めない文字で ERROR_INVALID_SID だが、部分の後に `)` `,` `;` が続くときだけ受け取り先へ NULL を書く。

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
- Windows NT\CurrentVersion の InstallationType はワークステーションで Client、サーバーで Server で、大きさは同じ。sake は見せる Windows (Home) の Client を持つ。
- KEY_WOW64_64KEY と KEY_WOW64_32KEY の両方は ERROR_INVALID_PARAMETER (0x57) で、受け取り先は NULL。関数の値で返すだけで、最後のエラーはどれも変えない。

## アクセス制御の一覧 (guest/acls.golden・aclforms.golden・rawptr.golden、CI の Windows、2026-12-22)

- InitializeAcl は大きさを 4 の倍数に切り下げ、版は 2〜4 を受ける。頭は大きさ (+2) から書く。
- 項目を足す四つの API の断りの順: SID (ERROR_INVALID_SID)、一覧の版を読む (読めなければ access violation)、今の版か渡した版が 4 を超える (ERROR_REVISION_MISMATCH)、旗 (ERROR_INVALID_FLAGS)、正しくない一覧 (ERROR_INVALID_ACL)、入る所が無い (ERROR_ALLOTTED_SPACE_EXCEEDED)。足した一覧の版は今の版と渡した版の大きい方。
- AddAce は読めない一覧でも例外を起こさずに ERROR_INVALID_PARAMETER。項目の並びは一つずつ頭 (+0) から読み、読めなければ access violation。SID は見ない。種類は渡した版だけで決まり (組の 4 は 3 から、5〜8 は 4 から。一覧の今の版は効かない)、9 から先と 0〜3 はどの版でも置ける。
- GetAce と GetAclInformation は一覧を頭から読み、読めなければ種類や番号によらず access violation。項目が一覧をはみ出すとき、GetAclInformation の使ったバイトは一覧の大きさで、空きは 0。項目の大きさは 4 より小さくても (0 でも) そのまま足して次の項目へ進む。
- IsValidAcl の項目: 組 (4) は +8 の 16 ビットが 1 で版 3 から、二つの SID を +12 から持つ。0x13 は部分が一つ以上の SID を持つ。0x12 と 0x15 は項目の後の中身まで正しいときだけ正しい。0x16 から先の知らない種類は大きさ 4 から正しく、4 の倍数でなくてもよい。

## キーの名前の区切り (RegOpenKeyExA、guest/regslash.golden、808)

- 先頭が `\` の名前 (`\` だけ・`\\` も) は HKEY_CURRENT_USER でも HKEY_LOCAL_MACHINE でも ERROR_BAD_PATHNAME (161) で、
  受け取り先を NULL にする。最後のエラーは変えない。
- 終わりの `\` と途中の続いた `\\` は飛ばして開く (`Software\`・`Software\\Microsoft` は開ける)。

## セキュリティ記述子 (guest/acls.golden・aclforms.golden・rawptr.golden、CI の Windows、2026-12-22)

- GetSecurityDescriptorDacl は、一覧があれば一覧の番地・ある・既定の順に書く。無ければ、ないの後に、制御の旗によらず既定へ 0 を書き、一覧の番地は書かない。
- GetSecurityDescriptorLength は制御の旗 (+2) から読み、版を確かめない。SID と一覧の大きさはそれぞれの頭だけから読み、4 の倍数に切り上げて足す。
- IsValidSecurityDescriptor は NULL も読めない番地も ERROR_INVALID_SECURITY_DESCR で FALSE にし、例外を起こさない。

## 再起動の後のファイルの置き換え (guest/instcalls.golden、2026-12-22、808、体験版 c02c)

- HKEY_LOCAL_MACHINE の SYSTEM\CurrentControlSet\Control\Session Manager は読むために開け、最後のエラーは変えない。置き換えの予定が無ければ、値 PendingFileRenameOperations2 は ERROR_FILE_NOT_FOUND (2) で、大きさを 0 にする。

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

## 名前と SID の引き合い (LookupAccountSid・LookupAccountName、guest/accounts.golden・rawptrk.golden)

- LookupAccountSid は、入れ物に収まらなければ名前と領域の両方の大きさに 0 を含めた長さを書いて 122。名前の番地が NULL でも大きさが足りれば成功する。SID が NULL か壊れていれば 87、知らなければ 1332。部分の数を版より先に読み、種類を名前より先に書く。
- LookupAccountName は、成功すると SID の大きさを変えず、領域の大きさに 0 を除く長さを書く。NULL・空・`\` の名前は BUILTIN。
- `領域\` で引けるのは BUILTIN・機械・NT SERVICE・NT VIRTUAL MACHINE・Window Manager だけで、後の三つは種類が 5 (決まった組)。領域に領域を付けた形は `Mandatory Label\Mandatory Label` だけ引ける。`NT AUTHORITY\Everyone` のように領域の無い組は NT AUTHORITY を付けても引ける。
- LocalService・NetworkService は引けるが LocalSystem は引けない。NT SERVICE・NT VIRTUAL MACHINE・Window Manager の下の組は領域を付けないと引けない。
- 機械の名前を引く機械に指すと、成功しても最後のエラーは 203。
- LookupPrivilegeName は、LUID が NULL なら 1780、特権でなければ 1313。成功の最後のエラーは 0。
- GetUserNameW は、収まらなくても入る分の文字を書き、大きさに 0 を含めた長さを書いて 122。
- advapi32 は LookupAccountSidLocal を公開しない。

## レジストリの値の上書きと削除 (guest/regrandom.golden)

windows-2025 の i686、CP1252 で固定シードの 16 手を 4 列測った。手元の CP932 でも 30 回同じ。各手の後の default と a は
RegQueryValueExA の戻り値・型・バイト数・4 バイトの受け取り先を順に示す。初期値は型が 0xaaaaaaaa、受け取り先が 0xcccccccc。

- RegSetValueExA で空の名前に書くと NULL で読める。a と A も同じ値を指し、REG_BINARY と REG_DWORD を上書きすると型と長さが共に変わる。
- 長さ 0 の REG_BINARY も値として残る。読み出すと成功し、型 3 と長さ 0 を書き、データ先は変えない。RegDeleteValueA で消すと次の照会は 2 を返す。
- 値が無いと型は 0 になる。データ先が NULL なら長さも 0 になり、データ先があれば渡した長さとデータ先の両方が残る。
- 4 バイトの REG_BINARY に 3 バイトの領域、または REG_DWORD に 0 バイトの領域を渡すと 234 を返し、型と必要長 4 を書く。データ先は変えない。
  2 バイトの REG_BINARY を 4 バイトの領域に読むと先頭 2 バイトだけを書き、後ろの 2 バイトは残る。

## SetEntriesInAclA・W (guest/setacl.golden)

答えは戻り値の Win32 の番号で、最後のエラーは使わない。

- 受け取り先が NULL なら 87。次に古い一覧を確かめ、正しくなければ (版 1・5、大きさや項目の壊れたもの) 受け取り先に触れずに 87。
  版 3 は通り、版はそのまま。以後の失敗は受け取り先に NULL を書く。
- 項目は順に確かめる。MultipleTrusteeOperation が 0 でない、仕方が 1〜6 でない (NOT_USED_ACCESS も)、継承の旗が 0x1F を超える、
  持ち主の形が 0・1・3・4 でないか SID が正しくなければ 87。知らない名前は 1332。仕方は持ち主より先に確かめる。
  pMultipleTrustee と TrusteeType は見ない。
- 名前の `CURRENT_USER` (大小文字は問わない) は今の利用者、他は LookupAccountName と同じ (空の名前と NULL の名前は BUILTIN の領域)。
- 項目が無ければ古い一覧のまま (順も直さない)。古い一覧も無ければ受け取り先は NULL で 0。
- 項目を入れるときは、権利が 0 の古い項目 (引き継いだものも) を落とし、引き継いだ項目 (旗 0x10) を後へ移して変えない。
- 明示の項目に、許しの後の拒みがあると順の崩れた一覧で、GRANT と DENY は古い項目にまとめず、足す許しは明示の項目の最後に置く。
- 足す拒みと監査は先頭に、足す許しは古い一覧の最初の許しがあった所に、頼んだ順で置く。今回足した項目は後の項目の相手にならない。
- GRANT は同じ持ち主・同じ旗の拒みから権利を落とし (0 になれば除く)、同じ持ち主・同じ旗の許しの全てに足す (無ければ足す)。
- SET は持ち主の許しと拒みを旗によらず除いて足す。DENY は同じ旗の拒みの全てに足す (無ければ足す)。
- REVOKE は持ち主の許し・監査・警報を除き、拒みは残す。
- 監査 (仕方 5・6) は旗 0x40・0x80 と継承の旗の項目で、同じ継承の旗で同じ成否の監査があれば権利を足す。
- 継承の旗に 0x10 のある項目は何もしない。
- OBJECTS_AND_SID と OBJECTS_AND_NAME の持ち主は型付きの項目 (種類 5〜7) を作り、ObjectsPresent はそのまま書く。型付きの持ち主は
  同じ ObjectsPresent と GUID の型付きの項目だけ、素の持ち主は素の項目だけが相手。OBJECTS_AND_NAME の ObjectsPresent に
  ビット 1 か 2 があれば 87 (型の名前を引くディレクトリのサービスが無い)。
- 新しい一覧の大きさは、古い大きさ (無ければ 8) から除いた項目を引いて足した項目を足したもの。0xFFFF を超えれば 87。
  版は古い版 (無ければ 2) で、型付きの項目があれば 4。

## なりすましのトークン (guest/imperson.golden・guest/rawptrk.golden)

- ImpersonateSelf は呼んだスレッドだけをなりすまさせる (新しく作ったスレッドは継がない)。3 を超える水準は ERROR_BAD_IMPERSONATION_LEVEL で、今のなりすましはそのまま。RevertToSelf はなりすましていなくても TRUE。
- 匿名と識別の水準の間は、OpenProcessToken・ImpersonateSelf・CreateFile が ERROR_BAD_IMPERSONATION_LEVEL (名前の無い CreateEvent は通る)。OpenThreadToken は匿名なら ERROR_CANT_OPEN_ANONYMOUS、識別で OpenAsSelf が偽なら ERROR_BAD_IMPERSONATION_LEVEL。sake はこの二つの水準の ImpersonateSelf で止まる。
- OpenThreadToken の調べる順: 受け取り先、スレッドのハンドル、ハンドルの権利 (THREAD_QUERY_INFORMATION か THREAD_QUERY_LIMITED_INFORMATION)、なりすまし、求めた権利 (0 は ERROR_ACCESS_DENIED)。
- DuplicateToken(Ex) の調べる順: 受け取り先、種類 (ERROR_INVALID_PARAMETER)、水準、ハンドル、TOKEN_DUPLICATE、元の水準。DuplicateToken の作るハンドルは TOKEN_DUPLICATE を持たない。
- 総称の権利: GENERIC_READ は TOKEN_QUERY と TOKEN_DUPLICATE、GENERIC_WRITE は特権を変える権利、GENERIC_EXECUTE はどれも持たない。
- 疑似ハンドル -4・-5・-6 は GetTokenInformation だけが受ける (複製は ERROR_INVALID_HANDLE)。

## アクセスの判定 (guest/accesscheck.golden、2026-12-26、CI の windows-2025)

- AccessCheck の調べる順: 引数の番地 (998)、求める権利の総称の旗 (1360)、トークン (開いていないかトークンでなければ 6、TOKEN_QUERY が無ければ 5、プロセスのトークンは 1309、匿名の水準は 1346)、記述子 (NULL と所有者か組の無いものは 1338、触れなければ 998、版の違いは 1305)、定義の無い旗 (0x0CE00000)、ACCESS_SYSTEM_SECURITY、特権の組の大きさ、一覧。
- 定義の無い旗と、持たない SeSecurityPrivilege の要る ACCESS_SYSTEM_SECURITY は、TRUE を返して権利を与えず (成否 0)、最後のエラーは 5 と 1314。特権の組の旗は書かない。
- 特権の組の大きさが 20 に足りなければ 20 を書いて FALSE と 122。20 以上なら、失敗で抜けるときも先に特権の数 0 を書く。
- 所有者なら READ_CONTROL と WRITE_DAC を先に持つ (拒みの項目で消えない)。所有者の権利 (S-1-3-4) の項目があれば持たず、その項目が所有者に効く。
- 項目は順に見て、旗ごとに先の許可か拒みが勝つ。継ぐためだけの項目は効かない。項目のマスクは読み替えず、MAXIMUM_ALLOWED の答えは総称の旗や予約の旗もそのまま返す。
- MAXIMUM_ALLOWED は持てる権利の全てを答え、一覧が無ければ写像の GENERIC_ALL と名指した権利を答える。求める権利が 0 なら拒む。
- 成否の受け取り先が NULL だと利用者の番地で access violation になる。
- 上げた利用者 (CI) では Administrators と「Administrators の組のローカル アカウント」への許可が効く。上げていないトークンでは拒むためだけの組で、許可は効かない (CheckTokenMembership の答えと同じ)。


## 名前付きのセキュリティと継承 (guest/namedsec.golden、CI の windows-2025)

- 親に総称の権利や作成者の項目を置くと、親の一覧は効く項目と継ぐためだけの項目に分かれる。子のファイルは OI の項目を、子のフォルダは CI・OI・NP に従う項目を受ける。CREATOR OWNER と CREATOR GROUP は持ち主と組に置き換わり、OWNER RIGHTS は置き換わらない。
- 親の一覧を置くと、保護していない子孫の一覧は計算し直される (名指しの項目が先、継いだ項目が後)。継いだ印 (0x10) のある入力は、保護しない置き方では捨て、保護する置き方では印を落とす。
- 制御の語は 0x8404、保護した一覧は 0x9404。移動は次の伝播まで記述子をそのまま持ち、複写は新しい記述子を受ける。
- DACL を渡さずに PROTECTED・UNPROTECTED だけを指定すると ERROR_ACCESS_DENIED。
- GetNamedSecurityInfo の成功は最後のエラーを 87 にする。SetNamedSecurityInfo は DACL を渡したときと失敗 (1307・1314・1336) のときだけ最後のエラーを変える。上げていないトークンが置ける持ち主は利用者だけ (ほかは 1307) で、SACL は 1314。
- 開くときの断り: 空の DACL のファイルはどの権利でも開けない (SYNCHRONIZE が要る)。読みだけを許した DACL では読みは通り、書きは ERROR_ACCESS_DENIED、削除は親の権利で通る。

## ハンドルで引くセキュリティ (guest/handlesec.golden、CI の windows-2025)

- 触れてよいかはハンドルを開いた権利で決まる。引くには READ_CONTROL (GENERIC_READ・WRITE・ALL も持つ)、DACL を置くには WRITE_DAC と READ_CONTROL の両方、所有者と組を置くには WRITE_OWNER だけが要る。部分を指定しない呼び出しはどのハンドルでも成功する。足りなければ ERROR_ACCESS_DENIED。
- NULL のハンドルは ERROR_INVALID_HANDLE で、受け取り先に触れない。閉じたハンドルは引く部分の受け取り先を NULL にしてから ERROR_INVALID_HANDLE。
- イベントは、DACL を引くと中身の無い記述子が返って最後のエラーが ERROR_INVALID_HANDLE になり、置くと ERROR_NO_SECURITY_ON_OBJECT。
- フォルダーのハンドルで置いた DACL は下に受け継がれる。開いた後に名前を変えたファイルには、そのハンドルで置ける。
- 成功と失敗の最後のエラーは名前で引く関数と同じで、引く成功は 87、DACL を置く成功は 1008、所有者と組だけを置く成功は変えない。

## 資格情報を名前に直す関数 (guest/credmarshal.golden、rawptr.golden)

- 名前は `@@`、種類の 1 文字 (1 から 5 が `B`〜`F`)、中身。BinaryBlob (3) は種類の文字の後に 07 08 0C 0A 0D、BinaryBlobForSystem (5) は 08 07 0C 0A 0D の 5 文字が入る。
- CredUnmarshalCredential は BinaryBlob (3) の名前を読まない。Marshal が作った名前をそのまま渡しても ERROR_INVALID_PARAMETER。
- 種類の文字が 64 文字の表にあれば、中身が読めなくても種類の受け取り先にその値を書く。
- A 版でも構造体の中の利用者の名前は UTF-16。A と W の違いは直した名前の文字の幅だけ。
- CredGetSessionTypes は種類 1 から 6 に 3、0 と 7 以上に 0。NULL の配列は数が 0 でも 1780。成功すると最後のエラーは 0。
- CredFree に読めない番地を渡すと、LocalFree と同じに ERROR_NOACCESS。

## 資格情報の置き場 (guest/credstore.golden、rawptr.golden、CI の windows-2025)

- 同じ名前を置く場所は種類ごと。汎用 (1) と domain の見えるパスワード (4) だけは一つの場所を分け合う。名前は大文字と小文字を区別しない。
- domain のパスワードと証明書 (2・3) は `分野\名前` の `\` の前で引く。末尾の一つの点は除いて置く。CredRead はこの名前の一致だけで引き、CredReadDomainCredentials は TargetName だけを使って、同じ名前、最初の `.` の前、末尾の合う `*.` の形、`*Session` の順に種類ごとに一つを選び、新しく書いた順に返す。`*.` と `*Session` で合ったものの Flags は 0x20。`*` は CredReadDomainCredentials には合わない。
- 並びは、CRED_PERSIST_SESSION のものが新しく書いた順、続けて LOCAL_MACHINE、ENTERPRISE (guest/credorder.golden)。残る二つの中は、置き場のファイル (`Microsoft\Credentials` の下。LOCAL_MACHINE は `%LOCALAPPDATA%`、ENTERPRISE は `%APPDATA%`) の名前の順。
- ファイル名は MD5(名前空間の UTF-16 ‖ 属性の番号 (4 バイト) ‖ 名前の UTF-16 ‖ 種類 (4 バイト)) の 32 桁の十六進。大文字と小文字は書いたとおり。種類は domain の見えるパスワード (4) だけ汎用の 1。利用者名・blob・コメントは入らない。こた の指示 (2026-12-27) で lsasrv.dll (10.0.26100.10248) の `CredpGenerateCredentialFilename`・`CredpParseTargetName` をクリーンルーム式に読み、CI の windows-2025 で作ったファイル名で確かめた (例: 汎用の `a` は F22896018C4BAA221A0479908071CC84)。DLL はリポジトリに置かない。
- TargetName は `名前空間:属性=名前` に分ける。属性は `target`・`name`・`batch`・`interactive`・`service`・`network`・`networkcleartext`・`remoteinteractive`・`cachedinteractive` (番号 0〜8、大文字と小文字を区別しない)。この形でない名前は、汎用と汎用の証明書が名前空間 `LegacyGeneric`、domain のパスワードと証明書が `Domain`、domain の見えるパスワードは `\` があれば前が名前空間で後が名前。属性は `target`。
- 書いた名前空間は、`Domain` が domain のパスワードと証明書だけ、ほかは汎用と汎用の証明書だけ。属性 `name` は書けない。名前が空でも 87。
- 種類の名前空間で属性 `target` の資格情報だけが、全部を並べる旗の無い列挙に名前だけで出る。CredRead は、前置きを付けて引くと前置きを付けた形、付けずに引くと置いた名前を返す。
- domain の名前の `TERMSRV/ホスト` は、ホストの形を調べる。
- domain のパスワードの blob は読み出しで返さない。証明書の blob (PIN) を置くと、カードの証明書が無ければ SCARD_E_NO_SUCH_CERTIFICATE。
- domain の種類の対象の名前は、`"*+,/:;<=>?[]|` と空白を持たず、`.` で区切った部分は 63 単位まで、全体は 253 単位まで。引くとき (CredRead・CredDelete) は空白と部分の長さを調べず、256 単位まで。
- 利用者の名前 (2・4) は、分野は空白が無く部分が 63 単位まで、名前は 256 単位まで。`名前@分野` の分野は英数字と `-` `_` と ASCII の外の字。分野の末尾の点は除いて置く。
- 触れない引数は、番地の先を読む前の例外を含めて ERROR_INVALID_PARAMETER。CredEnumerate と CredReadDomainCredentials は、ほかを調べる前に数と表の受け取り先へ 0 を書き、書けなければ例外になる。

## LSA の問い合わせ (guest/lsaquery.golden・x64lsaquery.golden、CI の windows-2025)

- LsaQueryInformationPolicy: 区分 0・9・10・11 は STATUS_INVALID_PARAMETER で受け取り先を NULL にし、13 は受け取り先に触れない。1・2・4 は 0x1 で開いたハンドルでは拒まれる。区分 16 は 0x1 で返り、中身は 0 と同じ塊の中を指す三つの番地。
- LsaEnumerateAccountRights: 権利の無い SID の STATUS_OBJECT_NAME_NOT_FOUND は、ハンドルの権利より先に調べる。閉じた・NULL のハンドルでは受け取り先に触れない。
- LsaLookupNames・LsaLookupSids: 参照する領域は、名前を引くときは入力に現れた順、SID を引くときは台帳のある領域 (BUILTIN と機械) が後。台帳のある領域の名前は終わりの 0 の分を持たない。引けない番号の名前は、ほかに引けた SID があれば 16 進 8 桁、無ければ空。

## 性能カウンター (perflib V2、guest/perfctr.golden・x64perfctr.golden)

- PerfStartProviderEx の ProviderContext は NULL でよく、NULL でなければ ContextSize が 24 (x64 は 40) 以上。
- PerfSetCounterSetInfo は組の GUID が重なれば 183、大きさが足りないかカウンターが無ければ 87。雛形の ProviderGuid は見ない。番号の重なるカウンターも登録できる。
- 値の書き方は型の 0x100 のビットと参照の属性だけで決まり、Size の欄は見ない。合わない書き方は 87、無い番号は 1168。
- インスタンスの塊は、32 バイトの見出し、カウンターごとの 8 バイトの枠、名前の順で、大きさは 8 の倍数。同じ組・番号・名前 (大小を区別しない) は 183。
- 値を書くのと消すのは、作った提供側と違うハンドルからもできる。
- この process の組は利用側から見えず、PerfAddCounters は指定ごとに状態 4200 を書く。指定の Size は 40 以上で残り以下。PerfQueryCounterData は 48 バイトの見出しだけを返し、入れ物が足りなければ 8。

## GetUserProfileDirectoryW に渡すトークン (guest/usertoken.golden、CI の windows-2025)

- 読めるのは疑似ハンドル -4 と -6、なりすまし中の -5、TOKEN_QUERY のあるトークンのハンドル。
- NULL は長さの有無によらず ERROR_INVALID_HANDLE。他は長さが NULL なら ERROR_INVALID_PARAMETER。
- 他の値 (権利の足りないトークン、トークンでないハンドル、閉じたハンドル、なりすましていない -5) は ERROR_INVALID_HANDLE で、入れ物も長さも変えない。

## HKEY_CURRENT_USER の下の WOW64 の見え方 (guest/regwowcreate.golden・guest/regwowhandle.golden、CI の Windows、2027-01-01)

- HKEY_CURRENT_USER の下のキーは、開いたハンドルを親にしても、KEY_WOW64_64KEY と KEY_WOW64_32KEY のどちらでも同じキー。両方の印は ERROR_INVALID_PARAMETER で受け取り先は NULL。
- Software\Classes\CLSID は別。32 ビットのプロセスが KEY_WOW64_32KEY で作ったキーは、印なしと KEY_WOW64_32KEY と Software\Classes\Wow6432Node\CLSID の下で開け、KEY_WOW64_64KEY では ERROR_FILE_NOT_FOUND。sake は Software\Classes の下の、プロセスの幅と違う見え方で止まる。


## イベントログへ書く側

guest/eventsrc・x64eventsrc (32bit と x64 で同じ)。書いたものを読む関数は扱わないので、見たのは答えと最後のエラー。

- `RegisterEventSourceA/W`: サーバーが NULL か空で名前があれば、毎回違うハンドル。プロセスで最初に成った登録は最後のエラーを 0 にし、後の登録は変えない。名前が NULL か空なら NULL と 87。
- `ReportEvent`: 成ると TRUE で最後のエラーは 203。確かめの順と値は次のとおり。
  1. 数が 0 でないのに配列か要素が NULL なら 87 (ハンドルが NULL でも)。
  2. ハンドルが NULL か解いたものなら 6。
  3. 大きさがあるのにデータが NULL なら 1783。
  4. 数が 256 超、データが 61440 超、ちょうど 32767 字の W の文字列があれば 1734。
  5. 大きさの合計が超えれば 87。
  6. 種類が 0・1・2・4・8・16 でなければ 23。
- 大きさの合計は、文字列ごとに終わりの 0 を足した UTF-16 のバイトと、データのバイトの和。65464 まで成る (一つなら 32731 字)。登録した名前の長さ (1 から 200 字) には依らない。
- `DeregisterEventSource`: 開いたハンドルは TRUE で最後のエラーは変えない。NULL と解いたハンドルは FALSE と 6。
- 扱わないもの (名前を付けて止める): 他の機械のサーバー、NULL でない SID、大きさの上限の近くの ASCII の外の字のある A の文字列。

## ETW の提供者の関数

guest/etwprov・x64etwprov (32bit と x64 で同じ)。追跡のセッションは無い。

- `EventRegister`: GUID か受け取り先が NULL なら 87 (最後のエラーにも置く) で、受け取り先は変えない。成る登録は最後のエラーを変えない。
- `EventUnregister`: 開いた登録は 0。他は 6 (最後のエラーにも置く)。
- `EventSetInformation`: 区分、情報の NULL、ハンドル、中身の順に確かめる。
  - 区分 0 は NULL と長さ 0 で 0、情報があれば 87。区分 1 と 4 から 7 は NULL で 50。区分 2 と 3 は NULL で 87。
  - 区分 2 (提供者の特性) は、3 バイト未満が 87、長さの欄と長さが違うか名前が 0 で終わらないか 0 が一つ余ると 1392、二度目は 31。1392 と 31 と 6 は最後のエラーにも置き、87 と 50 は置かない。
- `EventWrite`: 記述子が NULL なら 87、ハンドルが開いていなければ 6、他は 0。数とデータは見ない。最後のエラーは変えない。
- `EventWriteString`: ハンドルが開いていなければ 6、文字列が NULL なら 87。
- `EventEnabled`・`EventProviderEnabled`: 常に FALSE。
- `EventActivityIdControl`: 1 は今の番号を返し、2 は置き、3 は新しい番号を返す (今の番号は変えない)。4 は入れ替え、5 は今の番号を返して新しい番号を置く。知らない操作は 87 (最後のエラーにも置く)、番号が NULL なら 87。
- 扱わないもの (名前を付けて止める): 区分 8 以上と、中身を測っていない区分と情報の組、名前の後に項目のある特性、NULL の記述子の `EventWriteTransfer`・`EventWriteEx`、知らない操作で番号が NULL の `EventActivityIdControl`。

## SDDL の文字列から記述子へ

guest/sddlconv・x64sddlconv (32bit と x64 で同じ)。`ConvertStringSecurityDescriptorToSecurityDescriptorA/W`。

- 文字列か受け取り先が NULL なら 87、版が 1 でなければ 1305 (どちらも大きさは変えない)。読めない文字列は大きさに 0 を書き、記述子の受け取り先は変えない。
- 組の印 `O:`・`G:`・`D:`・`S:` は大文字だけで、順は問わず一度ずつ。他の印と二度目は 87。空の文字列は空の記述子。
- 記述子は頭、システムの一覧、許可の一覧、所有者、組の順。
- `O:`・`G:` の値は SID の短い名前か `S-...`。印の後の空白は飛ばさない (`O: BA` は 1337)。無ければ 1332、知らない名前は 1337。
- `D:`・`S:` の旗は `P`・`AR`・`AI`・`NO_ACCESS_CONTROL` (大文字と小文字を区別しない)。`NO_ACCESS_CONTROL` の後に項目は置けない (87)。
- 項目は 6 つの欄 (違う数は 87)。閉じていなければ 1336、知らない種類は 1804、旗は 1004、権利は 1336、空の SID は 1332。
- 権利は 2 文字の名前の並び (後に数を置ける) か、10 進・8 進・0x の数 (32 ビットを超えれば全ビット)。`S:` の `ML` の項目は `NW`・`NR`・`NX` だけ。
- 対象の型のある項目があると一覧の版は 4。
- 扱わないもの (名前を付けて止める): 条件の項目 (`XA`)、`D:` の後に `(` の無い項目、項目の後の余分な文字、両方の型か型の無い `OA`、ASCII の外の字のある A の文字列。
- `LA`・`LG` は機械の SID に 500・501 を足す (機械の SID は入れるたびに違うので記録には入れない)。

## サービス制御マネージャー

guest/services・x64services (32bit と x64 で同じ)。昇格していない利用者の値は、同じプロセスで `CreateRestrictedToken` の `LUA_TOKEN` になりすまして測った。CI の昇格した値との違いは guest/windows-2025/services.diff。

- `OpenSCManager` が昇格していない利用者に与えるのは接続、列挙、鎖の状態の問い合わせ、読み取り制御 (と `MAXIMUM_ALLOWED`)。他は 5、`ACCESS_SYSTEM_SECURITY` は 1314。
- データベースは NULL か `ServicesActive` (大文字と小文字を区別しない)。`ServicesFailed` は 1065、空と他の名前は 123。開けると最後のエラーは 0。
- `OpenService`: 開いていないハンドルは 6、NULL の名前は 487、空か `/`・`\` は 123、256 字を超えると 1783、無いサービスは 1060。
- `CreateService`: 6、NULL の名前の 487、作るアクセスが無い 5 の順。
- サービスのハンドルを受ける関数にマネージャーや違うハンドルを渡すと 6。`CloseHandle` はマネージャーを閉じない (6)。
- サービスでないプロセスでは、`StartServiceCtrlDispatcher` は初め 1063、後は 1056。`RegisterServiceCtrlHandler` は 0 で、最後のエラーは起動の受け付けを呼ぶ前は 0xC0000005、後は変えない。
- 0 でないハンドルの `SetServiceStatus` と、NULL の引数の `RegisterServiceCtrlHandler` はプロセスが落ちる。

設定と記述子の関数 (guest/svcconfig・x64svcconfig): `QueryServiceConfigA`・`W`、`QueryServiceConfig2W`、`ChangeServiceConfigA`・`W`、`ChangeServiceConfig2A`・`W`、`QueryServiceObjectSecurity`、`SetServiceObjectSecurity` は、NULL のハンドルでは 0 と 6 で、何も書かない。マネージャーを渡すと、`QueryServiceObjectSecurity` は読み取り制御の無いハンドルで 5、`SetServiceObjectSecurity` は版が 1 でない記述子で 87、昇格していない利用者の正しい記述子で 5、他の関数は 6。

`BuildTrusteeWith{Sid,Name}` は TRUSTEE の 5 欄を書き (MultipleTrustee と操作と種類は 0、形は SID が 0、名前が 1)、x64 の詰め物には触れない。`BuildExplicitAccessWithName` は権利・仕方・継承の 3 語の後に名前の形の TRUSTEE を書く。どれも最後のエラーを変えない (`guest/trustee.c`)。

## GetFileSecurity・SetFileSecurity (`guest/getsec.c`)

- `SetFileSecurity` は総称の権利を写した DACL をそのまま置く。親から項目を足さず、既に在る下のものは変えない。情報の引数の PROTECTED・UNPROTECTED は見ず、守りは記述子の制御の語の 0x1000、継承の印は 0x100 と 0x400 の両方があるときだけ付く。DACL の無い記述子は NULL の DACL を置く。
- 印の無いフォルダーの下に作ったものは、項目にも制御の語にも継承の印が無い。後で親に名前で DACL を付けると、印の項目があれば他の項目を残し、無くて前の親から受け継いだとおりの一覧なら入れ替える。どちらも印が付く。
- 確かめる順は、空の名前 (123)、部分が無い (5)、名前の誤り、SACL (1314)。版の違う記述子は 1305、置く所有者か組が無ければ 1338、正しくない一覧は 1336。昇格していなければ所有者は利用者だけで、他は 1307。
- `GetFileSecurity` は足りなければ要る大きさを書いて 122。LABEL だけなら頭だけの 20 バイト。成功しても最後のエラーは変えない。
