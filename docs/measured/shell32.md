# shell32 を Windows 実機で測った規則

## DragAcceptFiles (guest/dragaccept.golden、808、2026-12-20)

- ウィンドウの拡張様式の WS_EX_ACCEPTFILES (0x10) を、fAccept が真なら立て、偽なら下ろす (GetWindowLongA(GWL_EXSTYLE) で見える)。
- 様式が変わらなくても WM_STYLECHANGING と WM_STYLECHANGED を送る。wParam は GWL_EXSTYLE (0xffffffec)、STYLESTRUCT は前と後の拡張様式。
- 最後のエラーは変えない。ただし WM_STYLECHANGED の既定の処理が題名の欄のアイコンを尋ねるとき (docs/measured/user32.md)、プロセスで最初の一度は 0 になる。
