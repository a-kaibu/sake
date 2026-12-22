# shell32 を Windows 実機で測った規則

## DragAcceptFiles (guest/dragaccept.golden、808、2026-12-20)

- ウィンドウの拡張様式の WS_EX_ACCEPTFILES (0x10) を、fAccept が真なら立て、偽なら下ろす (GetWindowLongA(GWL_EXSTYLE) で見える)。
- 様式が変わらなくても WM_STYLECHANGING と WM_STYLECHANGED を送る。wParam は GWL_EXSTYLE (0xffffffec)、STYLESTRUCT は前と後の拡張様式。
- 最後のエラーは変えない。ただし WM_STYLECHANGED の既定の処理が題名の欄のアイコンを尋ねるとき (docs/measured/user32.md)、プロセスで最初の一度は 0 になる。

## ExtractIconA (guest/dxutwin.golden、808 と CI の Windows、体験版 4907)

- 実行ファイルの番号 0 のアイコンはハンドルを返し、最後のエラーは ERROR_RESOURCE_ENUM_USER_STOP (0x3B02) になる
- そのハンドルを hIcon にしたクラスの最初の重なるウィンドウは、CreateWindowExA の最初のメッセージの前に最後のエラーを
  ERROR_INVALID_HANDLE にする。同じクラスの次のウィンドウは変えない

## ExtractIconA と在るディレクトリの SHGetFileInfoA (guest/seldir.golden、808、2026-12-22、体験版 c02c)

- ExtractIconA (C:\Windows\system32\imageres.dll、-3): 呼ぶたびに違うハンドル、最後のエラー 0x3B02 (ERROR_RESOURCE_ENUM_USER_STOP)。DestroyIcon は TRUE (最後のエラーは変えない)、二度目は 0 と 0x57A。
- 無い番号 -31999 は 0 と最後のエラー 0。無いファイルも途中の無い道筋も 0 と 2。空の名前は 0 と 0x57。
- フォルダーの絵は Windows の版ごとに違うので、golden には「描くと画素が変わる」ことだけがある。sake は自分の絵を描く。
- SHGetFileInfoA (SHGFI_ICONLOCATION だけ、属性 0 でも 0x10 でも同じ): 在るディレクトリは 1 で imageres.dll の -3、C:\ は -1033。最後のエラーは C:\・C:\Windows・C:\Windows\System32 が 0、C:\Program Files (x86) と利用者のスタートメニュー・プログラムのフォルダーが 0x3F0 (ERROR_NO_TOKEN)。

## SHGetFileInfoA・SHGetFolderPathW (guest/shdir.golden、808、2026-12-22、体験版 c02c)

- SHGetFileInfoA (ディレクトリの属性、SHGFI_ICONLOCATION | SHGFI_USEFILEATTRIBUTES): 1、最後のエラー 0。アイコンのハンドル 0、番号 -3、属性 0、szDisplayName は C:\Windows\system32\imageres.dll と終わりの 0 だけ、szTypeName は先頭の 0 だけを書く。名前が空なら番号は -1033。大きさ 0 も SHGFI_SMALLICON・SHGFI_OPENICON も答えを変えない。
- SHGFI_USEFILEATTRIBUTES が無く、名前のものが無ければ 0 と ERROR_FILE_NOT_FOUND で、SHFILEINFOA に触れない。
- SHGetFolderPathW: 最後のエラーは Windows とプログラムのフォルダーと CSIDL_COMMON_APPDATA が 0、他の公開・利用者のフォルダーが 0x3F0 (ERROR_NO_TOKEN)。CSIDL_FLAG_CREATE の付いた CSIDL_APPDATA は 0xB7。旗 1 は 0、旗 2 は S_OK と 0x3F0。CSIDL_DRIVES は E_FAIL と 0、0x3F は E_INVALIDARG で最後のエラーは変わらない (どちらも入れ物に触れない)。

## SHGetSpecialFolderLocation の CSIDL_PROGRAM_FILES (guest/shfolder.golden、808、2026-12-21)

- S_OK で項目 3 個の ITEMIDLIST を返し、最後のエラーは 0。SHGetPathFromIDListA は成功し、道はユーザーのフォルダの下でない。

## ShellExecuteExA (guest/runas.golden、808、2026-12-21、体験版 c02c)

- SHELLEXECUTEINFOA は体験版 c02c の Inno Setup の形: cbSize 60、fMask 0x800540 (SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOZONECHECKS)、hwnd・lpDirectory NULL、nShow 1。lpFile は自分の実行ファイルの完全な道筋、lpParameters は "/child"。
- 動詞 runas: UAC の確認を出す。「はい」なら TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のハンドル (待てて、終了コードが読める)。取り消すと FALSE、最後のエラー 0x4C7 (ERROR_CANCELLED)、hInstApp 5、hProcess NULL (1 回目の測り。sake は「はい」とする)。
- 動詞 NULL: 確認を出さずに TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のハンドル。
- どちらの子もコマンド行は引用符つきの名前・空白一つ・引数 (後ろが " /child")、今のディレクトリは親のもの (実行ファイルのディレクトリで起こした親)。
- 無いファイルの runas は確認を出さずに FALSE、最後のエラー 2、hInstApp 2 (SE_ERR_FNF)、hProcess NULL (lpParameters NULL)。
- 探りの終了コードは 42 (3 回目、$p.ExitCode で見た)。出力は 2 回目と 3 回目でバイトごとに同じ。
