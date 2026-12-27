# wtsapi32 (端末のセッション) の測定

## WTSRegisterSessionNotification・WTSUnRegisterSessionNotification (wtsnotif.golden、2026-12-21、日本語版 Windows 808)

- LoadLibraryA("wtsapi32.dll") は成功し、最後のエラーは ERROR_FILE_NOT_FOUND (2) になる。表の他の DLL は 0 にする。GetProcAddress は最後のエラーを変えない。
- 登録はウィンドウごとに数える。NOTIFY_FOR_THIS_SESSION を二度と NOTIFY_FOR_ALL_SESSIONS を一度登録すると、外す呼び出しは三度 TRUE、四度目は FALSE と ERROR_FILE_NOT_FOUND。
- 登録は、その種類がウィンドウに初めてなら最後のエラーを 0 にし、既に在れば変えない。外す呼び出しの成功は変えない。
- NULL、壊したウィンドウ、2 の種類は FALSE と ERROR_INVALID_PARAMETER。
- どの呼び出しもメッセージを送らない。

## 端末のセッション (guest/wtsquery.golden、CI の windows-2025)

- コンソールの利用者のセッションと、番号 0 の切れた Services がある。無いセッションの番号は番号の問い合わせだけ成功し、他は ERROR_FILE_NOT_FOUND (水準つきの情報は 1733)。
- 成功後の最後のエラーは、自分のセッションの利用者・機械・窓の端末・状態・詳しい情報が 1008、番号は変えず、他は 0。
- `WTSOpenServer` はどの名前でも開ける。問い合わせは `.` と届かない名前で ERROR_INVALID_PARAMETER、一覧は 5 と 1722。
