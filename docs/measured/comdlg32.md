# comdlg32 の実機の測定

## GetFileTitle の A と W (guest/filetitle.h・titlefirst.c、808 の日本語版 Windows 11、2026-12-22)

格子: 7 字 (`a` `\` `/` `.` `*` `[` と、A の 0x83 / W の U+30BD) の長さ 0 から 4 の全ての文字列、手で選んだ道筋、出力の大きさ、道筋の中の一単位 (W は 1 から 0xFFFF の全て)。W と A (932) の出力は 808 と SHA-256 で同じ。

- 名前は最後の `\` の後ろで、`/` は他の字と同じ。終わりの `\` 一つは落とし、そのときは前の `.` を残す。
- `\` で終わらない相対の道筋では、終わりの `.` を全て落とす。`*` のすぐ後の `.` は残す。`X:\` からの道筋では、どの長さでも残す。
- 808 の HKEY_CLASSES_ROOT で NeverShowExt を持つ種類の拡張子は、名前の初めでなければ見せない: .accountpicture-ms・.appref-ms・.desklink・.library-ms・.lnk・.mapimail・.mydocs・.pif・.scf・.search-ms・.searchConnector-ms・.url・.website・.zfsendtotarget (大小はどちらでも)。他の拡張子は見せる (808 の HideFileExt は 0)。 CI の英語版 Windows Server 2025 は「登録されている拡張子は表示しない」の設定のままなので、.txt・.exe・.jpg なども隠す (scripts/ci/windows-2025/filetitle.diff)。sake は 808 に合わせる。
- 在るファイルやディレクトリでも、渡した綴りのまま (C:\Users の表示名にはならない)。
- 名前と終わりの 0 が大きさ (WORD) に収まれば 0 を返して書き、収まらなければ要る大きさを返して何も書かない。NULL の出力先は、W は要る大きさ、A は収まれば 0。
- A の足りない大きさは、終わりを除いた道筋や ASCII でない名前では、要る大きさでない数を返す (`a.lnk` は 6 で最後のエラー 87、`a\bc\` は 10)。sake は止まる。
- NULL の道筋は -10 で、最後のエラーを変えない。空の道筋も -10 で、プロセスで初めの (NULL でない) 呼び出しだけが最後のエラーを 0 にする。他の答えは最後のエラーを 0 にする。
- 808 では `a.c`・`a.C`・`a.Rb` のように、808 に後から入れたソフトウェアが登録した拡張子の初めの呼び出しが、最後のエラーを 126 にする。Windows の決まりではないので sake は 0 にする。
- 空でない道筋の初めの呼び出しは、ole32・oleaut32・propsys・windows.storage を読み込む (guest/delaymods.golden)。
- 格子に入れない道筋: `.`・`..`・`C:` はドライブの表示名、`C:\` は -1、`\` で始まる道筋は UNC の表示名か -1・-2・-6・-11・-12、256 字を越える相対の道筋は `PC`。sake は止まる。
