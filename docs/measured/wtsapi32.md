# wtsapi32 (端末のセッション) の測定

## WTSRegisterSessionNotification・WTSUnRegisterSessionNotification (wtsnotif.golden、2026-12-21、日本語版 Windows 808)

- LoadLibraryA("wtsapi32.dll") は成功し、最後のエラーは ERROR_FILE_NOT_FOUND (2) になる。表の他の DLL は 0 にする。GetProcAddress は最後のエラーを変えない。
- 登録はウィンドウごとに数える。NOTIFY_FOR_THIS_SESSION を二度と NOTIFY_FOR_ALL_SESSIONS を一度登録すると、外す呼び出しは三度 TRUE、四度目は FALSE と ERROR_FILE_NOT_FOUND。
- 登録は、その種類がウィンドウに初めてなら最後のエラーを 0 にし、既に在れば変えない。外す呼び出しの成功は変えない。
- NULL、壊したウィンドウ、2 の種類は FALSE と ERROR_INVALID_PARAMETER。
- どの呼び出しもメッセージを送らない。
