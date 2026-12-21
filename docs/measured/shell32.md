# shell32 を Windows 実機で測った規則

## DragAcceptFiles (guest/dragaccept.golden、808、2026-12-20)

- ウィンドウの拡張様式の WS_EX_ACCEPTFILES (0x10) を、fAccept が真なら立て、偽なら下ろす (GetWindowLongA(GWL_EXSTYLE) で見える)。
- 様式が変わらなくても WM_STYLECHANGING と WM_STYLECHANGED を送る。wParam は GWL_EXSTYLE (0xffffffec)、STYLESTRUCT は前と後の拡張様式。
- 最後のエラーは変えない。ただし WM_STYLECHANGED の既定の処理が題名の欄のアイコンを尋ねるとき (docs/measured/user32.md)、プロセスで最初の一度は 0 になる。

## CommandLineToArgvW (guest/cmdargv.golden、808)

- 初めの引数は `"` で始まれば次の `"` まで、他は空白か制御文字 (0x20 以下) まで。`\` は字のまま。
- 後の引数: `"` の前の `\` は二つで一つ、奇数なら残りが `"` を字にする。引用の中の `""` は字の `"` で、その後は引用の外と同じく空きで終わる。
- 空の行は実行ファイルのパス一つを返す。成功は最後のエラーを変えない。
