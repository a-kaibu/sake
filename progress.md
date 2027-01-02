# sake の進み具合

ソースから `sake-progress` が数えた。手で直さない。版: 2027-01-02T03:59 (UTC) の 841e95f5。


## 実際のアプリが使う関数

アプリ 33 本の import 表と、GetProcAddress で引くと見える名前から数えた。一覧は docs/app-imports。

| 数え方 | ある | 分母 | 割合 |
|---|---:|---:|---:|
| 初めて見るアプリ 21 本 (アプリの数で重み付け) | 11800 | 16603 | 71% |
| 直してきたアプリ 12 本 (同じ) | 4485 | 5067 | 88% |
| 全部 (同じ) | 16285 | 21670 | 75% |
| 全部の使われる関数の種類 | 2413 | 4847 | 49% |
| 公開の説明がある関数 | 2942 | 9794 | 30% |

### 使うのに、まだ無い関数 (全 2434 個のうち上から 40 個)

| DLL | 関数 | 使うアプリ |
|---|---|---|
| kernel32 | DeviceIoControl | 18 (47d8, 7-Zip, SQLite, Apache-httpd, CMake, Emacs, Firefox, GnuPG, Go, Node.js, OpenVPN, PHP, Python, Sysinternals, Thunderbird, VLC, WinSCP, Wireshark) |
| ws2_32 | WSAIoctl | 18 (35b2, Notepad++, Apache-httpd, CMake, Firefox, Nmap, Node.js, OpenVPN, PHP, PuTTY, Python, Sysinternals, Thunderbird, Tor, VLC, WinSCP, Wireshark, nginx) |
| ws2_32 | gethostbyname | 17 (35b2, SQLite, Apache-httpd, CMake, Emacs, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Tor, Unbound, VLC, WinSCP, Wireshark, nginx) |
| ws2_32 | gethostname | 17 (35b2, Notepad++, SQLite, Apache-httpd, CMake, Firefox, GnuPG, Nmap, Node.js, PHP, Sysinternals, Thunderbird, Tor, Unbound, VLC, Wireshark, nginx) |
| crypt32 | CertOpenStore | 16 (Notepad++, Apache-httpd, CMake, Emacs, Firefox, Node.js, OpenVPN, PHP, Python, Sysinternals, Thunderbird, Unbound, VLC, WinSCP, Wireshark, nginx) |
| advapi32 | DeregisterEventSource | 15 (35b2, Apache-httpd, Firefox, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Thunderbird, Tor, Unbound, WinSCP, Wireshark, nginx) |
| kernel32 | CompareStringEx | 15 (2199, 47d8, 7766, Notepad++, ripgrep, CMake, Firefox, Node.js, OpenVPN, PHP, PuTTY, Sysinternals, Thunderbird, Wireshark, nginx) |
| ws2_32 | WSAEventSelect | 15 (35b2, Notepad++, Apache-httpd, CMake, Emacs, GnuPG, Nmap, OpenVPN, PHP, PuTTY, Sysinternals, Unbound, VLC, WinSCP, Wireshark) |
| ws2_32 | gethostbyaddr | 15 (35b2, SQLite, Apache-httpd, Emacs, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Tor, Unbound, VLC, Wireshark, nginx) |
| ws2_32 | getservbyport | 15 (35b2, SQLite, Apache-httpd, Emacs, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Tor, Unbound, VLC, Wireshark, nginx) |
| comdlg32 | GetOpenFileNameW | 14 (7-Zip, CMake, Emacs, Firefox, GnuPG, NSIS, OpenVPN, PuTTY, Sysinternals, Thunderbird, Unbound, VLC, WinSCP, Wireshark) |
| kernel32 | AppPolicyGetProcessTerminationMethod | 14 (47d8, 7766, Notepad++, ripgrep, CMake, Firefox, Node.js, OpenVPN, PHP, PuTTY, Sysinternals, Thunderbird, Wireshark, nginx) |
| kernel32 | EnumSystemLocalesW | 14 (2199, 47d8, 7766, Notepad++, CMake, Firefox, NSIS, Node.js, PuTTY, Sysinternals, Thunderbird, WinSCP, Wireshark, nginx) |
| ws2_32 | WSAEnumNetworkEvents | 14 (35b2, Notepad++, Apache-httpd, CMake, Emacs, GnuPG, OpenVPN, PHP, PuTTY, Sysinternals, Unbound, VLC, WinSCP, Wireshark) |
| ws2_32 | getservbyname | 14 (35b2, SQLite, Apache-httpd, Emacs, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Tor, Unbound, Wireshark, nginx) |
| advapi32 | RegisterEventSourceW | 13 (Apache-httpd, Firefox, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Thunderbird, Tor, Unbound, Wireshark, nginx) |
| advapi32 | ReportEventW | 13 (Apache-httpd, Firefox, Nmap, Node.js, OpenVPN, PHP, Python, Sysinternals, Thunderbird, Tor, Unbound, Wireshark, nginx) |
| comdlg32 | GetSaveFileNameW | 13 (7-Zip, Notepad++, CMake, Firefox, GnuPG, NSIS, PuTTY, Sysinternals, Thunderbird, Unbound, VLC, WinSCP, Wireshark) |
| kernel32 | GetDateFormatEx | 13 (2199, 47d8, 7766, Notepad++, CMake, Firefox, Node.js, PHP, PuTTY, Sysinternals, Thunderbird, Wireshark, nginx) |
| kernel32 | GetTimeFormatEx | 13 (2199, 47d8, 7766, Notepad++, CMake, Firefox, Node.js, PHP, PuTTY, Sysinternals, Thunderbird, Wireshark, nginx) |
| kernel32 | IsValidLocaleName | 12 (2199, 47d8, 7766, Notepad++, CMake, Firefox, Node.js, PuTTY, Sysinternals, Thunderbird, Wireshark, nginx) |
| ws2_32 | WSACloseEvent | 12 (35b2, Notepad++, Apache-httpd, CMake, Emacs, GnuPG, Nmap, PHP, Sysinternals, Unbound, VLC, Wireshark) |
| ws2_32 | WSACreateEvent | 12 (35b2, Notepad++, Apache-httpd, CMake, Emacs, GnuPG, Nmap, PHP, Sysinternals, Unbound, VLC, Wireshark) |
| ws2_32 | WSASend | 12 (35b2, Apache-httpd, Emacs, Nmap, Node.js, OpenVPN, Python, Sysinternals, VLC, WinSCP, Wireshark, nginx) |
| ws2_32 | WSASocketW | 12 (35b2, CMake, Emacs, Firefox, Node.js, PHP, Python, Sysinternals, Thunderbird, VLC, Wireshark, nginx) |
| ws2_32 | inet_ntop | 12 (CMake, Emacs, Firefox, Nmap, OpenVPN, PHP, Python, Thunderbird, Unbound, VLC, WinSCP, Wireshark) |
| kernel32 | SetFileInformationByHandle | 11 (2199, Notepad++, ripgrep, Firefox, Go, Node.js, PHP, Python, Sysinternals, Thunderbird, Wireshark) |
| ws2_32 | WSARecv | 11 (35b2, Apache-httpd, CMake, Emacs, Node.js, OpenVPN, Python, Sysinternals, VLC, Wireshark, nginx) |
| ws2_32 | getnameinfo | 11 (35b2, Apache-httpd, Emacs, GnuPG, Nmap, OpenVPN, PHP, Python, VLC, WinSCP, Wireshark) |
| ws2_32 | inet_pton | 11 (Emacs, Firefox, Nmap, OpenVPN, PHP, Python, Thunderbird, Unbound, VLC, WinSCP, Wireshark) |
| advapi32 | CloseServiceHandle | 10 (Apache-httpd, Firefox, Nmap, OpenVPN, Sysinternals, Thunderbird, Tor, Unbound, VLC, Wireshark) |
| comdlg32 | CommDlgExtendedError | 10 (7-Zip, 9ecf, Emacs, Firefox, GnuPG, NSIS, Sysinternals, Thunderbird, Unbound, Wireshark) |
| netapi32 | NetApiBufferFree | 10 (35b2, SQLite, CMake, Firefox, GnuPG, OpenVPN, Sysinternals, Thunderbird, VLC, Wireshark) |
| ntdll | NtQueryInformationProcess | 10 (35b2, CMake, Firefox, GnuPG, Node.js, Python, Sysinternals, Thunderbird, VLC, Wireshark) |
| shell32 | Shell_NotifyIconW | 10 (Notepad++, CMake, Emacs, Firefox, OpenVPN, Sysinternals, Thunderbird, VLC, WinSCP, Wireshark) |
| user32 | SetLayeredWindowAttributes | 10 (113f, Notepad++, CMake, Emacs, Firefox, NSIS, Sysinternals, Thunderbird, VLC, Wireshark) |
| winmm | PlaySoundW | 10 (47d8, Firefox, NSIS, PuTTY, Python, Sysinternals, Thunderbird, VLC, WinSCP, Wireshark) |
| ws2_32 | WSARecvFrom | 10 (35b2, CMake, Emacs, Nmap, Node.js, OpenVPN, Python, Sysinternals, VLC, Wireshark) |
| ws2_32 | WSAWaitForMultipleEvents | 10 (35b2, Notepad++, Apache-httpd, CMake, Emacs, OpenVPN, PHP, Sysinternals, Unbound, VLC) |
| advapi32 | ControlService | 9 (Apache-httpd, Firefox, Nmap, OpenVPN, Sysinternals, Thunderbird, Tor, Unbound, Wireshark) |

## 参考: 実機の DLL が公開する名前の全て

| 全体 | 数 | 分母 | 割合 | |
|---|---:|---:|---:|---|
| Windows の関数 (32 ビット) | 3300 | 15033 | 21% | `████░░░░░░░░░░░░░░░░` |
| 同じく x64 から呼べる | 1755 | 15033 | 11% | `██░░░░░░░░░░░░░░░░░░` |
| COM の方法 | 3868 | 4481 | 86% | `█████████████████░░░` |

## Windows の関数

分母は、実機の Windows の DLL が公開する名前の全て (guest/exports*.golden)。文書の無い内部の名前も入るので、割合は低めに出る。

| DLL | 実装 | 公開 | 割合 | | x64 からも呼べる |
|---|---:|---:|---:|---|---:|
| ntdll | 5 | 2540 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 5 |
| kernel32 | 608 | 1664 | 36% | `███████░░░░░░░░░░░░░` | 340 |
| user32 | 491 | 1034 | 47% | `█████████░░░░░░░░░░░` | 364 |
| gdi32 | 295 | 993 | 29% | `█████░░░░░░░░░░░░░░░` | 129 |
| advapi32 | 175 | 851 | 20% | `████░░░░░░░░░░░░░░░░` | 175 |
| gdiplus | 451 | 630 | 71% | `██████████████░░░░░░` | 10 |
| rpcrt4 | 11 | 570 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 11 |
| ole32 | 37 | 479 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 36 |
| shell32 | 39 | 479 | 8% | `█░░░░░░░░░░░░░░░░░░░` | 39 |
| combase | 2 | 410 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| oleaut32 | 54 | 409 | 13% | `██░░░░░░░░░░░░░░░░░░` | 54 |
| shlwapi | 84 | 380 | 22% | `████░░░░░░░░░░░░░░░░` | 84 |
| opengl32 | 326 | 368 | 88% | `█████████████████░░░` | 0 |
| dnsapi | 14 | 351 | 3% | `░░░░░░░░░░░░░░░░░░░░` | 14 |
| d3dx9_35 | 129 | 334 | 38% | `███████░░░░░░░░░░░░░` | 0 |
| crypt32 | 14 | 310 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 14 |
| wininet | 36 | 299 | 12% | `██░░░░░░░░░░░░░░░░░░` | 36 |
| kernel.appcore | 2 | 266 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| dbghelp | 1 | 250 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| winmm | 64 | 192 | 33% | `██████░░░░░░░░░░░░░░` | 64 |
| ws2_32 | 30 | 181 | 16% | `███░░░░░░░░░░░░░░░░░` | 30 |
| imagehlp | 12 | 167 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 12 |
| wintrust | 1 | 165 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| ncrypt | 22 | 162 | 13% | `██░░░░░░░░░░░░░░░░░░` | 22 |
| imm32 | 9 | 137 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 9 |
| comctl32 | 36 | 118 | 30% | `██████░░░░░░░░░░░░░░` | 25 |
| windowscodecs | 107 | 117 | 91% | `██████████████████░░` | 107 |
| shcore | 4 | 97 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 4 |
| winhttp | 1 | 91 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| mpr | 2 | 85 | 2% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| uxtheme | 17 | 85 | 20% | `████░░░░░░░░░░░░░░░░` | 17 |
| wtsapi32 | 10 | 76 | 13% | `██░░░░░░░░░░░░░░░░░░` | 10 |
| bcrypt | 15 | 60 | 25% | `█████░░░░░░░░░░░░░░░` | 15 |
| glu32 | 23 | 52 | 44% | `████████░░░░░░░░░░░░` | 0 |
| d3d11 | 2 | 51 | 3% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| hid | 1 | 47 | 2% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| msvfw32 | 3 | 47 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 3 |
| dwmapi | 2 | 44 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| msacm32 | 21 | 44 | 47% | `█████████░░░░░░░░░░░` | 21 |
| usp10 | 22 | 44 | 50% | `██████████░░░░░░░░░░` | 22 |
| d3dcompiler_47 | 16 | 29 | 55% | `███████████░░░░░░░░░` | 16 |
| comdlg32 | 2 | 28 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 2 |
| psapi | 2 | 27 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 2 |
| cabinet | 4 | 26 | 15% | `███░░░░░░░░░░░░░░░░░` | 4 |
| ddraw | 8 | 22 | 36% | `███████░░░░░░░░░░░░░` | 0 |
| avrt | 2 | 20 | 10% | `██░░░░░░░░░░░░░░░░░░` | 2 |
| dxgi | 2 | 20 | 10% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| d3d12 | 8 | 18 | 44% | `████████░░░░░░░░░░░░` | 0 |
| d3d9 | 10 | 17 | 58% | `███████████░░░░░░░░░` | 0 |
| version | 8 | 17 | 47% | `█████████░░░░░░░░░░░` | 8 |
| msdmo | 6 | 15 | 40% | `████████░░░░░░░░░░░░` | 6 |
| d2d1 | 11 | 13 | 84% | `████████████████░░░░` | 1 |
| dsound | 3 | 12 | 25% | `█████░░░░░░░░░░░░░░░` | 3 |
| bcryptprimitives | 1 | 11 | 9% | `█░░░░░░░░░░░░░░░░░░░` | 1 |
| xaudio2_8 | 5 | 11 | 45% | `█████████░░░░░░░░░░░` | 0 |
| xaudio2_9 | 5 | 10 | 50% | `██████████░░░░░░░░░░` | 0 |
| xinput1_3 | 7 | 8 | 87% | `█████████████████░░░` | 7 |
| xinput1_4 | 7 | 8 | 87% | `█████████████████░░░` | 7 |
| dinput | 2 | 7 | 28% | `█████░░░░░░░░░░░░░░░` | 2 |
| sfc | 1 | 7 | 14% | `██░░░░░░░░░░░░░░░░░░` | 1 |
| dinput8 | 1 | 6 | 16% | `███░░░░░░░░░░░░░░░░░` | 1 |
| d3d8 | 1 | 5 | 20% | `████░░░░░░░░░░░░░░░░` | 0 |
| msimg32 | 3 | 5 | 60% | `████████████░░░░░░░░` | 3 |
| xinput9_1_0 | 4 | 5 | 80% | `████████████████░░░░` | 4 |
| x3daudio1_7 | 2 | 2 | 100% | `████████████████████` | 0 |
| dwrite | 1 | 1 | 100% | `████████████████████` | 1 |

公開する名前をまだ測っていない DLL (実装の数だけ): d3d10 2、d3d10_1 2、msvcrt 439、userenv 1

## COM のインターフェイス

「中身が無い」は、表に場所はあるが呼ぶと止まる方法。分母は sake の表にあるインターフェイスだけで、表に載せていないインターフェイスは数えていない。

| DLL | インターフェイス | 中身あり | 中身が無い | 割合 | |
|---|---:|---:|---:|---:|---|
| d2d1 | 29 | 496 | 173 | 74% | `██████████████░░░░░░` |
| d3d11 | 48 | 713 | 11 | 98% | `███████████████████░` |
| d3d12 | 12 | 43 | 108 | 28% | `█████░░░░░░░░░░░░░░░` |
| d3d8 | 10 | 225 | 0 | 100% | `████████████████████` |
| d3d9 | 16 | 288 | 15 | 95% | `███████████████████░` |
| d3dcompiler_47 | 5 | 45 | 0 | 100% | `████████████████████` |
| d3dx9_35 | 5 | 156 | 0 | 100% | `████████████████████` |
| ddraw | 29 | 602 | 0 | 100% | `████████████████████` |
| dinput | 6 | 76 | 8 | 90% | `██████████████████░░` |
| dinput8 | 6 | 74 | 18 | 80% | `████████████████░░░░` |
| dsound | 8 | 105 | 3 | 97% | `███████████████████░` |
| dwrite | 24 | 317 | 94 | 77% | `███████████████░░░░░` |
| dxgi | 8 | 118 | 34 | 77% | `███████████████░░░░░` |
| ole32 | 7 | 44 | 66 | 40% | `████████░░░░░░░░░░░░` |
| oleaut32 | 1 | 6 | 11 | 35% | `███████░░░░░░░░░░░░░` |
| quartz | 5 | 28 | 36 | 43% | `████████░░░░░░░░░░░░` |
| shell32 | 4 | 22 | 0 | 100% | `████████████████████` |
| shlwapi | 1 | 14 | 0 | 100% | `████████████████████` |
| windowscodecs | 21 | 228 | 30 | 88% | `█████████████████░░░` |
| winmm | 12 | 80 | 6 | 93% | `██████████████████░░` |
| xaudio2_7 | 5 | 86 | 0 | 100% | `████████████████████` |
| xaudio2_9 | 7 | 102 | 0 | 100% | `████████████████████` |

<details><summary>中身の無い方法があるインターフェイス</summary>

| インターフェイス | 中身あり | 中身が無い |
|---|---:|---|
| IMalloc (ole32) | 8 | QueryInterface |
| ITaskbarList4 (ole32) | 6 | AddTab, DeleteTab, ActivateTab, SetActiveAlt, MarkFullscreenWindow, RegisterTab, UnregisterTab, SetTabOrder, SetTabActive, ThumbBarAddButtons, ThumbBarUpdateButtons, ThumbBarSetImageList, SetOverlayIcon, SetThumbnailTooltip, SetThumbnailClip, SetTabProperties |
| IWbemServices (ole32) | 4 | OpenNamespace, CancelAsyncCall, QueryObjectSink, GetObject, GetObjectAsync, PutClass, PutClassAsync, DeleteClass, DeleteClassAsync, CreateClassEnum, CreateClassEnumAsync, PutInstance, PutInstanceAsync, DeleteInstance, DeleteInstanceAsync, CreateInstanceEnumAsync, ExecQuery, ExecQueryAsync, ExecNotificationQuery, ExecNotificationQueryAsync, ExecMethod, ExecMethodAsync |
| IEnumWbemClassObject (ole32) | 4 | Reset, NextAsync, Clone, Skip |
| IWbemClassObject (ole32) | 4 | GetQualifierSet, Put, Delete, GetNames, BeginEnumeration, Next, EndEnumeration, GetPropertyQualifierSet, Clone, GetObjectText, SpawnDerivedClass, SpawnInstance, CompareTo, GetPropertyOrigin, InheritsFrom, GetMethod, PutMethod, DeleteMethod, BeginMethodEnumeration, NextMethod, EndMethodEnumeration, GetMethodQualifierSet, GetMethodOrigin |
| IPicture (oleaut32) | 6 | QueryInterface, AddRef, get_hPal, set_hPal, get_CurDC, SelectPicture, get_KeepOriginalFormat, put_KeepOriginalFormat, PictureChanged, SaveAsFile, get_Attributes |
| IMMDeviceEnumerator (winmm) | 6 | RegisterEndpointNotificationCallback, UnregisterEndpointNotificationCallback |
| IPropertyStore (winmm) | 4 | GetCount, GetAt, SetValue, Commit |
| IDWriteTextRenderer (d2d1) | 9 | DrawInlineObject |
| ID2D1Factory2 (d2d1) | 27 | CreateDrawingStateBlock1, CreateGdiMetafile, RegisterEffectFromStream, RegisterEffectFromString, UnregisterEffect, GetRegisteredEffects, GetEffectProperties |
| ID2D1Multithread (d2d1) | 3 | GetMultithreadProtected, Enter, Leave |
| ID2D1RectangleGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1RoundedRectangleGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1EllipseGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1GeometryGroup (d2d1) | 7 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1TransformedGeometry (d2d1) | 6 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1PathGeometry1 (d2d1) | 7 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen, Stream, ComputePointAndSegmentAtLength |
| ID2D1DrawingStateBlock1 (d2d1) | 8 | GetDescription1, SetDescription1 |
| ID2D1DCRenderTarget (d2d1) | 54 | CreateSharedBitmap, CreateMesh, FillMesh, FillOpacityMask |
| ID2D1HwndRenderTarget (d2d1) | 56 | CreateSharedBitmap, CreateMesh, FillMesh, FillOpacityMask |
| ID2D1BitmapRenderTarget (d2d1) | 53 | CreateSharedBitmap, CreateBitmapBrush, CreateMesh, FillMesh, FillOpacityMask |
| ID2D1Bitmap (d2d1) | 15 | GetColorContext |
| ID2D1CommandList (d2d1) | 5 | Stream |
| ID2D1Effect (d2d1) | 6 | GetPropertyCount, GetPropertyName, GetPropertyNameLength, GetType, GetPropertyIndex, SetValueByName, GetValueByName, GetValue, GetValueSize, GetSubProperties, SetInputCount, GetInput, GetInputCount |
| ID2D1DeviceContext (d2d1) | 76 | CreateSharedBitmap, CreateMesh, FillMesh, FillOpacityMask, CreateColorContext, CreateColorContextFromFilename, CreateColorContextFromWicColorContext, GetImageLocalBounds, GetImageWorldBounds, GetGlyphRunWorldBounds, DrawGdiMetafile, InvalidateEffectInputRectangle, GetEffectInvalidRectangleCount, GetEffectInvalidRectangles, GetEffectRequiredInputRectangles, FillOpacityMask, CreateFilledGeometryRealization, CreateStrokedGeometryRealization, DrawGeometryRealization, CreateInk, CreateInkStyle, CreateGradientMesh, CreateImageSourceFromWic, CreateLookupTable3D, CreateImageSourceFromDxgi, GetGradientMeshWorldBounds, DrawInk, DrawGradientMesh, DrawGdiMetafile1, CreateTransformedImageSource, CreateSpriteBatch, DrawSpriteBatch, CreateSvgGlyphStyle, DrawText1, DrawTextLayout1, DrawColorBitmapGlyphRun, DrawSvgGlyphRun, GetColorBitmapGlyphImage, GetSvgGlyphImage, CreateSvgDocument, DrawSvgDocument, CreateColorContextFromDxgiColorSpace, CreateColorContextFromSimpleColorProfile, BlendImage, GetPaintFeatureLevel, DrawPaintGlyphRun, DrawGlyphRunWithColorSupport |
| ID2D1GdiInteropRenderTarget (d2d1) | 3 | GetDC, ReleaseDC |
| ID2D1Device (d2d1) | 19 | CreatePrintControl, FlushDeviceContexts, GetDxgiDevice |
| ID3D11Device3 (d3d11) | 63 | CreateGeometryShaderWithStreamOutput, GetResourceTiling |
| ID3D10Device1 (d3d11) | 99 | DrawAuto, CreateGeometryShaderWithStreamOutput |
| ID3D11DeviceContext2 (d3d11) | 137 | DrawAuto, UpdateTileMappings, CopyTileMappings, CopyTiles, UpdateTiles, ResizeTilePool, TiledResourceBarrier |
| ID3D12Debug6 (d3d12) | 3 | EnableDebugLayer, SetEnableGPUBasedValidation, SetEnableSynchronizedCommandQueueValidation, SetGPUBasedValidationFlags, DisableDebugLayer, SetEnableAutoName, SetForceLegacyBarrierValidation |
| ID3D12Debug1 (d3d12) | 3 | EnableDebugLayer, SetEnableGPUBasedValidation, SetEnableSynchronizedCommandQueueValidation |
| ID3D12Debug2 (d3d12) | 3 | SetGPUBasedValidationFlags |
| ID3D12Tools (d3d12) | 3 | EnableShaderInstrumentation, ShaderInstrumentationEnabled |
| ID3D12DeviceRemovedExtendedDataSettings2 (d3d12) | 3 | SetAutoBreadcrumbsEnablement, SetPageFaultEnablement, SetWatsonDumpEnablement, SetBreadcrumbContextEnablement, UseMarkersOnlyAutoBreadcrumbs |
| ID3D12SDKConfiguration1 (d3d12) | 3 | SetSDKVersion, CreateDeviceFactory, FreeUnusedSDKs |
| ID3D12DeviceFactory (d3d12) | 3 | InitializeFromGlobalState, ApplyToGlobalState, SetFlags, GetFlags, GetConfigurationInterface, EnableExperimentalFeatures, CreateDevice |
| ID3D12DeviceConfiguration (d3d12) | 3 | GetDesc, GetEnabledExperimentalFeatures, SerializeVersionedRootSignature, CreateVersionedRootSignatureDeserializer |
| ID3D12Device (d3d12) | 7 | GetPrivateData, SetPrivateData, SetPrivateDataInterface, SetName, CreateCommandQueue, CreateCommandAllocator, CreateGraphicsPipelineState, CreateComputePipelineState, CreateCommandList, CheckFeatureSupport, CreateDescriptorHeap, CreateRootSignature, CreateConstantBufferView, CreateShaderResourceView, CreateUnorderedAccessView, CreateRenderTargetView, CreateDepthStencilView, CreateSampler, CopyDescriptors, CopyDescriptorsSimple, GetResourceAllocationInfo, GetCustomHeapProperties, CreateCommittedResource, CreateHeap, CreatePlacedResource, CreateReservedResource, CreateSharedHandle, OpenSharedHandle, OpenSharedHandleByName, MakeResident, Evict, CreateFence, GetCopyableFootprints, CreateQueryHeap, SetStablePowerState, CreateCommandSignature, GetResourceTiling, CreatePipelineLibrary, SetEventOnMultipleFenceCompletion, SetResidencyPriority, CreatePipelineState, OpenExistingHeapFromAddress, OpenExistingHeapFromFileMapping, EnqueueMakeResident, CreateCommandList1, CreateProtectedResourceSession, CreateCommittedResource1, CreateHeap1, CreateReservedResource1, GetResourceAllocationInfo1, CreateLifetimeTracker, RemoveDevice, EnumerateMetaCommands, EnumerateMetaCommandParameters, CreateMetaCommand, CreateStateObject, GetRaytracingAccelerationStructurePrebuildInfo, CheckDriverMatchingIdentifier, SetBackgroundProcessingMode, AddToStateObject, CreateProtectedResourceSession1, GetResourceAllocationInfo2, CreateCommittedResource2, CreatePlacedResource1, CreateSamplerFeedbackUnorderedAccessView, GetCopyableFootprints1, CreateShaderCacheSession, ShaderCacheControl, CreateCommandQueue1, CreateCommittedResource3, CreatePlacedResource2, CreateReservedResource2, CreateSampler2, GetResourceAllocationInfo3, OpenExistingHeapFromAddress1, CreateRootSignatureFromSubobjectInLibrary |
| IDirect3D9 (d3d9) | 16 | RegisterSoftwareDevice |
| IDirect3DDevice9 (d3d9) | 110 | EvictManagedResources, SetCursorProperties, SetCursorPosition, GetFrontBufferData, ValidateDevice, ProcessVertices, DrawRectPatch, DrawTriPatch, DeletePatch |
| IDirect3DVertexShader9 (d3d9) | 4 | QueryInterface |
| IDirect3DPixelShader9 (d3d9) | 4 | QueryInterface |
| IDirect3DSwapChain9 (d3d9) | 9 | GetFrontBufferData |
| IDirect3DStateBlock9 (d3d9) | 5 | QueryInterface |
| IDirect3DShaderValidator9 (d3d9) | 5 | QueryInterface |
| IDirectInputA (dinput) | 9 | RunControlPanel |
| IDirectInputW (dinput) | 9 | RunControlPanel |
| IDirectInputDeviceA (dinput) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile |
| IDirectInputDeviceW (dinput) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile |
| IDirectInput8A (dinput8) | 8 | RunControlPanel, EnumDevicesBySemantics, ConfigureDevices |
| IDirectInput8W (dinput8) | 8 | RunControlPanel, EnumDevicesBySemantics, ConfigureDevices |
| IDirectInputDevice8A (dinput8) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile, BuildActionMap, SetActionMap, GetImageInfo |
| IDirectInputDevice8W (dinput8) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile, BuildActionMap, SetActionMap, GetImageInfo |
| IDirectSoundBuffer8 (dsound) | 21 | SetFX, AcquireResources, GetObjectInPath |
| IDWriteFactory7 (dwrite) | 23 | CreateCustomFontCollection, RegisterFontCollectionLoader, UnregisterFontCollectionLoader, CreateFontFileReference, CreateCustomFontFileReference, RegisterFontFileLoader, UnregisterFontFileLoader, CreateTypography, CreateTextAnalyzer, CreateGlyphRunAnalysis, GetEudcFontCollection, CreateFontFallbackBuilder, CreateGlyphRunAnalysis, CreateGlyphRunAnalysis, CreateFontFaceReferenceFromFile, CreateFontFaceReference, GetSystemFontSet, CreateFontSetBuilder, CreateFontCollectionFromFontSet, GetFontDownloadQueue, ComputeGlyphOriginsWithoutTransform, ComputeGlyphOrigins, CreateFontSetBuilder, CreateInMemoryFontFileLoader, CreateHttpFontFileLoader, AnalyzeContainerType, UnpackFontFile, CreateFontFaceReference, CreateFontResource, GetSystemFontSet, CreateFontCollectionFromFontSet, CreateFontSetBuilder, CreateTextFormat, GetSystemFontSet |
| IDWriteTextFormat3 (dwrite) | 41 | SetFontAxisValues, GetFontAxisValues |
| IDWriteGdiInterop1 (dwrite) | 10 | CreateBitmapRenderTarget, GetMatchingFontsByLOGFONT |
| IDWriteTextLayout4 (dwrite) | 84 | SetPairKerning, GetPairKerning, InvalidateLayout, SetFontAxisValues, GetFontAxisValues |
| IDWriteFontCollection3 (dwrite) | 10 | GetFontSet, GetMatchingFonts, GetFontSet, GetExpirationEvent |
| IDWriteFontFamily2 (dwrite) | 10 | GetFontLocality, GetFontFaceReference, GetMatchingFonts, GetFontSet |
| IDWriteFontList2 (dwrite) | 7 | GetFontLocality, GetFontFaceReference, GetFontSet |
| IDWriteFont3 (dwrite) | 22 | Equals, GetFontFaceReference |
| IDWriteFontFace7 (dwrite) | 40 | GetGdiCompatibleGlyphMetrics, GetGdiCompatibleMetrics, GetGdiCompatibleGlyphAdvances, GetRecommendedRenderingMode, GetVerticalGlyphVariants, GetPaletteEntries, GetRecommendedRenderingMode, GetFontFaceReference, GetRecommendedRenderingMode, GetGlyphImageFormats, GetGlyphImageFormats2, GetGlyphImageData, ReleaseGlyphImageData, GetFontAxisValueCount, GetFontAxisValues, HasVariations, GetFontResource, Equals, GetFamilyNames, GetFaceNames, GetPaintFeatureLevel, CreatePaintReader |
| IDWriteFontFaceReference (dwrite) | 3 | CreateFontFace, CreateFontFaceWithSimulations, Equals, GetFontFaceIndex, GetSimulations, GetFontFile, GetLocalFileSize, GetFileSize, GetFileTime, GetLocality, EnqueueFontDownloadRequest, EnqueueCharacterDownloadRequest, EnqueueGlyphDownloadRequest, EnqueueFileFragmentDownloadRequest |
| IDWriteLocalFontFileLoader (dwrite) | 6 | CreateStreamFromKey |
| IDWriteFontFallback1 (dwrite) | 4 | MapCharacters |
| IDXGIFactory2 (dxgi) | 23 | CreateSwapChainForCoreWindow, CreateSwapChainForComposition |
| IDXGIOutput (dxgi) | 9 | FindClosestMatchingMode, WaitForVBlank, TakeOwnership, ReleaseOwnership, GetGammaControlCapabilities, SetGammaControl, GetGammaControl, SetDisplaySurface, GetDisplaySurfaceData, GetFrameStatistics |
| IDXGISwapChain3 (dxgi) | 21 | GetCoreWindow, Present1, IsTemporaryMonoSupported, GetRestrictToOutput, SetBackgroundColor, GetBackgroundColor, SetRotation, GetRotation, SetSourceSize, GetSourceSize, SetMaximumFrameLatency, GetMaximumFrameLatency, GetFrameLatencyWaitableObject, SetMatrixTransform, GetMatrixTransform, GetCurrentBackBufferIndex, CheckColorSpaceSupport, SetColorSpace1, ResizeBuffers1 |
| IDXGIResource1 (dxgi) | 13 | CreateSubresourceSurface |
| IDXGISurface2 (dxgi) | 12 | GetDC, ReleaseDC |
| IGraphBuilder (quartz) | 4 | AddFilter, RemoveFilter, EnumFilters, FindFilterByName, ConnectDirect, Reconnect, Disconnect, SetDefaultSyncSource, Connect, Render, AddSourceFilter, SetLogFile, Abort, ShouldOperationContinue |
| IMediaControl (quartz) | 7 | GetTypeInfoCount, GetTypeInfo, GetIDsOfNames, Invoke, RenderFile, AddSourceFilter, get_FilterCollection, get_RegFilterCollection, StopWhenReady |
| IMediaEvent (quartz) | 7 | GetTypeInfoCount, GetTypeInfo, GetIDsOfNames, Invoke, GetEventHandle, CancelDefaultHandling, RestoreDefaultHandling, FreeEventParams, GetNotifyFlags |
| IBasicAudio (quartz) | 7 | GetTypeInfoCount, GetTypeInfo, GetIDsOfNames, Invoke |
| IWICBitmapDecoder (windowscodecs) | 11 | QueryCapability, Initialize, GetDecoderInfo |
| IWICImagingFactory (windowscodecs) | 18 | CreateDecoderFromFileHandle, CreateDecoder, CreateColorTransformer, CreateBitmapFromHBITMAP, CreateBitmapFromHICON, CreateComponentEnumerator, CreateFastMetadataEncoderFromDecoder, CreateFastMetadataEncoderFromFrameDecode, CreateQueryWriter, CreateQueryWriterFromReader |
| IWICImagingFactory2 (windowscodecs) | 18 | CreateDecoderFromFileHandle, CreateDecoder, CreateColorTransformer, CreateBitmapFromHBITMAP, CreateBitmapFromHICON, CreateComponentEnumerator, CreateFastMetadataEncoderFromDecoder, CreateFastMetadataEncoderFromFrameDecode, CreateQueryWriter, CreateQueryWriterFromReader, CreateImageEncoder |
| IWICBitmapEncoder (windowscodecs) | 12 | GetEncoderInfo |
| IPropertyBag2 (windowscodecs) | 3 | Read, Write, CountProperties, GetPropertyInfo, LoadObject |

</details>

## Linux

システムコールの分母は Linux の i386 の表の番号の数。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| i386 のシステムコール | 298 | 451 | 66% |
| Arm64 のシステムコール | 222 | - | - |
| 実機と比べている C のプログラム | 26 | - | - |

## Mac

libSystem と AppKit などは本物の名前の一覧をまだ持たないので、数だけ。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| libSystem の名前 | 306 | - | - |
| libobjc の名前 | 23 | - | - |
| Foundation・CoreFoundation の名前 | 22 | - | - |
| AppKit の名前 | 87 | - | - |
| 実機と比べている Objective-C のプログラム | 55 | - | - |

## 体験版

届いた段の記録 (docs/trial-stages.tsv)。合否を見るのはタイトル画面まで。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| タイトル画面まで届いた | 8 | 8 | 100% |
| 画面で合否を見ている | 8 | 19 | 42% |

## 負債

2026-12-26T10:59 (UTC) と今の比べ。上の五つは architecture.toml の上限の合計で、増える変更は検査で落ちる。

| 負債 | 始め | 今 |
|---|---:|---:|
| 状態に触る側に残る計算 | 4172 | 0 |
| 失敗を隠しうる所 | 261 | 0 |
| 試験も証明も無い pub fn | 1138 | 0 |
| 取り違えやすい引数の pub fn | 398 | 0 |
| Flux の検査を外した所 | 0 | 15 |
| 300 行を超えるファイル | 929 | 64 |
| 扱わない使い方の種類 | 2337 | 2755 |
| 断る所 | 4112 | 1173 |
| 純粋な側の割合 (%) | 48 | 85 |

製品のコードは 670446 行 (空行・コメント・試験・証明・開発の道具を除く)。

```mermaid
pie showData
  title 製品のコードの置き場 (行)
  "純粋 (状態を引数で受ける)" : 570510
  "ゲストの状態に触る" : 95562
  "ホストに触る" : 4374
```

```mermaid
xychart-beta
  title "純粋な側の割合 (%)"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01", "12-31 18", "01-02 01", "01-02 03", "01-02 03"]
  y-axis "数"
  line [48, 50, 50, 50, 51, 52, 53, 55, 55, 61, 61, 61, 61, 76, 82, 84, 84, 85]
```

```mermaid
xychart-beta
  title "状態に触る側に残る計算"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01", "12-31 18", "01-02 01", "01-02 03", "01-02 03"]
  y-axis "数"
  line [4172, 3372, 3212, 3202, 2645, 1961, 1381, 636, 586, 372, 372, 372, 372, 120, 0, 0, 0, 0]
```

```mermaid
xychart-beta
  title "失敗を隠しうる所"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01", "12-31 18", "01-02 01", "01-02 03", "01-02 03"]
  y-axis "数"
  line [261, 261, 261, 261, 237, 64, 43, 35, 35, 34, 34, 34, 34, 0, 0, 0, 0, 0]
```

```mermaid
xychart-beta
  title "300 行を超えるファイル"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01", "12-31 18", "01-02 01", "01-02 03", "01-02 03"]
  y-axis "数"
  line [929, 956, 958, 958, 994, 915, 916, 935, 926, 291, 291, 291, 289, 110, 87, 67, 66, 64]
```

<details><summary>crate ごとの扱わない使い方</summary>

| crate | 理由の種類 | 断る所 |
|---|---:|---:|
| sake-user32 | 0 | 807 |
| sake-dxgi | 16 | 57 |
| sake-services | 0 | 47 |
| sake-windowscodecs | 0 | 45 |
| sake-gdi32 | 0 | 42 |
| sake-kernel32 | 0 | 33 |
| sake | 0 | 31 |
| sake-windowscodecs-core | 31 | 15 |
| sake-msacm32 | 0 | 13 |
| sake-winmm | 28 | 12 |
| sake-comctl32 | 0 | 10 |
| sake-dsound | 0 | 10 |
| sake-gdiplus | 0 | 10 |
| sake-dwrite | 0 | 8 |
| sake-wow | 0 | 8 |
| sake-d3d9 | 0 | 7 |
| sake-ddraw | 0 | 5 |
| sake-media | 5 | 4 |
| sake-d3d12 | 0 | 3 |
| sake-ole32 | 0 | 3 |
| sake-quartz | 0 | 3 |
| sake-advapi32-core | 102 | 0 |
| sake-cabinet-core | 4 | 0 |
| sake-comctl32-core | 60 | 0 |
| sake-comdlg32-core | 5 | 0 |
| sake-crypt32-core | 23 | 0 |
| sake-d2d1-core | 29 | 0 |
| sake-d3d11-core | 81 | 0 |
| sake-d3d12-core | 37 | 0 |
| sake-d3d9-core | 97 | 0 |
| sake-d3dx9-core | 56 | 0 |
| sake-ddraw-core | 69 | 0 |
| sake-dinput-core | 13 | 0 |
| sake-dnsapi-core | 11 | 0 |
| sake-dsound-core | 20 | 0 |
| sake-dwrite-core | 27 | 0 |
| sake-gdi32-core | 219 | 0 |
| sake-gdiplus-core | 92 | 0 |
| sake-gl | 21 | 0 |
| sake-imagehlp-core | 16 | 0 |
| sake-imm32-core | 7 | 0 |
| sake-kernel32-core | 469 | 0 |
| sake-media-core | 12 | 0 |
| sake-mpr-core | 1 | 0 |
| sake-msacm32-core | 16 | 0 |
| sake-net-core | 25 | 0 |
| sake-ole32-core | 54 | 0 |
| sake-oleaut32-core | 63 | 0 |
| sake-quartz-core | 18 | 0 |
| sake-registry-core | 19 | 0 |
| sake-rpcrt4-core | 3 | 0 |
| sake-shell32-core | 62 | 0 |
| sake-shlwapi-core | 23 | 0 |
| sake-user32-core | 693 | 0 |
| sake-usp10-calls | 26 | 0 |
| sake-uxtheme-core | 10 | 0 |
| sake-version-core | 20 | 0 |
| sake-win16-core | 8 | 0 |
| sake-winapi | 5 | 0 |
| sake-winfiles | 3 | 0 |
| sake-wininet-core | 19 | 0 |
| sake-winmm-core | 108 | 0 |
| sake-wtsapi32-core | 8 | 0 |
| sake-xaudio2-core | 21 | 0 |

</details>
