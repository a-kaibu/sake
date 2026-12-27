# LSA のポリシー (advapi32)

管理者に上げていないプロセスの答え。日本語版 Windows 実機 808 (整合性の水準は中、32 ビット、ビルド 26300) と、CI の Windows で
管理者の組を外したトークン (`CreateRestrictedToken` の LUA_TOKEN) になりすまして取った値は一致した (2026-12-27)。

| `LsaOpenPolicy` の DesiredAccess | NTSTATUS | ハンドル |
| --- | --- | --- |
| 0x1 (VIEW_LOCAL_INFORMATION) | 0 | 0 でない |
| 0x800 (LOOKUP_NAMES) | 0 | 0 でない |
| 0x801 | 0 | 0 でない |
| 0x810 (CREATE_ACCOUNT と LOOKUP_NAMES) | 0xC0000022 | 0 に書き換わる |
| 0x000F0FFF (POLICY_ALL_ACCESS) | 0xC0000022 | 0 に書き換わる |

- `LsaOpenPolicy` は開けても開けなくても最後のエラーを 0 にする。
- 開いたハンドル (0x1・0x800・0x801) への `LsaAddAccountRights` は 0xC0000022 で、最後のエラーを変えない。
- 管理者に上げたプロセスは違う: 0x810 と 0x000F0FFF も開け、0x800 のハンドルの `LsaAddAccountRights` は成功して方針を書き換える
  (0x1 のハンドルは 0xC0000060)。開いたハンドルの権利でなく、呼ぶプロセスで決まる。
