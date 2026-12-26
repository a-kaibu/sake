# PSAPI の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`) から決めた規則。規則を変えるときは golden を測り直す。
CI のランナーとの違いは `guest/windows-2025/<名前>.diff` に置く。

## EnumProcessModules (guest/procmods.golden、808、2026-12-22、体験版 35b2)

- 入れ物が足りなくても TRUE。入れ物には収まるだけのハンドルを丸ごと書き、端数の所には触らない。要る大きさはいつも全ての分。
- 成功は最後のエラーを変えない。NULL のプロセスは FALSE と ERROR_INVALID_HANDLE。
- 先頭は実行ファイル、ntdll、kernel32 で、その後の並びは走らせるたびに変わる。

## export の名前 (guest/exportsdev.golden)

psapi.dll は 27 個の名前を export する。hid.dll の名前も同じゲストで測った。

## 一緒に読み込まれる DLL (808、2026-12-22、体験版 35b2)

表の DLL を一つだけ読み込む新しいプロセスと、動作を一つだけする新しいプロセスで、増えた DLL を測った (二回ずつ同じ)。幾つも
読み込んだプロセスの集まりは、それぞれの集まりの和だった (guest/procmods.golden)。集まりは `crates/sake/src/win/companions.rs` の
`CLOSURES` と `Deed::loads` に置く。

| 動作 | 増えた DLL |
|---|---|
| ウィンドウを作る | uxtheme combase rpcrt4 msctf msvcrt |
| 初めてウィンドウを見せる | kernel.appcore bcryptprimitives sechost oleaut32 textinputframework oleacc |
| CoInitializeEx (一本のスレッド) | kernel.appcore msvcrt bcryptprimitives uxtheme |
| CoInitializeEx (複数のスレッド) | kernel.appcore msvcrt bcryptprimitives |
| CreateDXGIFactory1 | dxcore crypt32 directxdatabasehelper combase kernel.appcore msvcrt cfgmgr32 bcryptprimitives |
| D3D11CreateDevice (WARP) | d3d10warp uxtheme と、CreateDXGIFactory1 と同じもの |
| WSAStartup | なし |
| socket (UDP) | mswsock |
| GetSystemMetrics | uxtheme combase rpcrt4 |
| RegisterDeviceNotificationW | sechost cfgmgr32 |
| SHGetFolderPathW・SHGetKnownFolderPath・SHGetSpecialFolderPathA | windows.storage combase rpcrt4 advapi32 msvcrt sechost shcore shlwapi |
| SHGetSpecialFolderLocation | 上と、kernel.appcore bcryptprimitives uxtheme ole32 oleaut32 cfgmgr32 clbcatq sspicli propsys virtdisk profapi |
| SHGetMalloc | windows.storage combase rpcrt4 advapi32 msvcrt sechost |
| CommandLineToArgvW | shcore |
| GetUserNameA | sspicli |
| CoCreateGuid | bcryptprimitives |
| WinHttpGetIEProxyConfigForCurrentUser | iphlpapi nsi dhcpcsvc6 rpcrt4 dhcpcsvc |
| waveOutGetNumDevs・waveInGetNumDevs・mixerGetNumDevs | winmmbase cfgmgr32 sechost rpcrt4 mmdevapi msvcp_win wdmaud.drv wdmaud2.drv shcore avrt combase devobj audioses bcryptprimitives msacm32.drv msacm32 midimap |
| joyGetPosEx | user32 win32u gdi32 gdi32full msvcp_win imm32 dinput advapi32 msvcrt sechost rpcrt4 inputhost combase coremessaging hid setupapi cfgmgr32 bcryptprimitives devobj cryptbase kernel.appcore wintrust crypt32 msasn1 uxtheme |

増えないと測った関数: TextOutA、GetTextMetricsA、LoadIconA、LoadCursorA、EnumDisplayDevicesA、RegisterRawInputDevices、ImmGetContext、
SetWindowTextA、RegOpenKeyExA、CoTaskMemAlloc、timeGetTime、timeBeginPeriod、joyGetNumDevs、GetFileVersionInfoSizeA、CryptGenRandom。

何を読み込むかを測っていない、DLL を読み込む関数 (DirectSoundCreate や DirectDrawCreate など。表の行の `loads Unmeasured`) を呼んだ後の
一覧は、推測せずに止める。

## 関数を一つ呼んだ後に読み込まれている DLL (guest/deedmods.golden、808、2026-12-22、3 回同じ、体験版 9ecf)

呼ぶ関数の DLL だけを名前で読み込んでから呼んだ。

- InitCommonControls と CreateStreamOnHGlobal は何も読み込まない。
- ImageList_Read は GetSystemMetrics と同じく combase・rpcrt4・uxtheme を読み込む。
- OleInitialize は CoInitialize と同じく bcryptprimitives・kernel.appcore・msvcrt・uxtheme を読み込む。
- DragAcceptFiles は、ウィンドウを作った後の集まりに advapi32・sechost・windows.storage を足す (SHGetMalloc と同じ)。
- SystemParametersInfoA は、sake の答えるどの操作でも GetSystemMetrics と同じ三つだけを読み込む。手元のドライブの道筋の
  WNetGetUniversalNameA は何も読み込まない (guest/spimods.golden)。
- CI の Windows Server 2025 は、DragAcceptFiles の後に wintypes も読み込んでいる (guest/windows-2025/deedmods.diff)。
- psapi を取り込むゲストの数 (count) は、NAMES の他に exe・ntdll・kernel32・kernelbase・psapi の五つを含む。

## GetProcessMemoryInfo (guest/procmem.golden)

- 長さが 40 (x64 は 72) より短いと、ハンドルを見る前に FALSE で ERROR_INSUFFICIENT_BUFFER (122。NULL のハンドルでも同じ)。他は収まる一番新しい版 (40・44・56) を書き、cb はその長さ。
- プロセスのハンドルは QUERY_INFORMATION か QUERY_LIMITED_INFORMATION が要る (無ければ ERROR_ACCESS_DENIED)。NULL とスレッドの疑似ハンドルは ERROR_INVALID_HANDLE。
- sake は確定したページを全て作業セットに入れる (Windows は触るまで入れない)。プールの量は 0。
