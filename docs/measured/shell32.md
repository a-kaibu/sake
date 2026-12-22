# shell32 を Windows 実機で測った規則

## CommandLineToArgvW (guest/cmdargv.golden、808)

- 初めの引数は `"` で始まれば次の `"` まで、他は空白か制御文字 (0x20 以下) まで。`\` は字のまま。
- 後の引数: `"` の前の `\` は二つで一つ、奇数なら残りが `"` を字にする。引用の中の `""` は字の `"` で、その後は引用の外と同じく空きで終わる。
- 空の行は実行ファイルのパス一つを返す。成功は最後のエラーを変えない。

## DragAcceptFiles (guest/dragaccept.golden、808、2026-12-20)

- ウィンドウの拡張様式の WS_EX_ACCEPTFILES (0x10) を、fAccept が真なら立て、偽なら下ろす (GetWindowLongA(GWL_EXSTYLE) で見える)。
- 様式が変わらなくても WM_STYLECHANGING と WM_STYLECHANGED を送る。wParam は GWL_EXSTYLE (0xffffffec)、STYLESTRUCT は前と後の拡張様式。
- 最後のエラーは変えない。ただし WM_STYLECHANGED の既定の処理が題名の欄のアイコンを尋ねるとき (docs/measured/user32.md)、プロセスで最初の一度は 0 になる。

## ExtractIconA (guest/dxutwin.golden、808 と CI の Windows、体験版 4907)

- 実行ファイルの番号 0 のアイコンはハンドルを返し、最後のエラーは ERROR_RESOURCE_ENUM_USER_STOP (0x3B02) になる
- そのハンドルを hIcon にしたクラスの最初の重なるウィンドウは、CreateWindowExA の最初のメッセージの前に最後のエラーを
  ERROR_INVALID_HANDLE にする。同じクラスの次のウィンドウは変えない

## SHGetSpecialFolderLocation の CSIDL_PROGRAM_FILES (guest/shfolder.golden、808、2026-12-21)

- S_OK で項目 3 個の ITEMIDLIST を返し、最後のエラーは 0。SHGetPathFromIDListA は成功し、道はユーザーのフォルダの下でない。

## ShellExecuteExA (guest/runas.golden、808、2026-12-21、体験版 c02c)

- SHELLEXECUTEINFOA は体験版 c02c の Inno Setup の形: cbSize 60、fMask 0x800540 (SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOZONECHECKS)、hwnd・lpDirectory NULL、nShow 1。lpFile は自分の実行ファイルの完全な道筋、lpParameters は "/child"。
- 動詞 runas: UAC の確認を出す。「はい」なら TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のハンドル (待てて、終了コードが読める)。取り消すと FALSE、最後のエラー 0x4C7 (ERROR_CANCELLED)、hInstApp 5、hProcess NULL (1 回目の測り。sake は「はい」とする)。
- 動詞 NULL: 確認を出さずに TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のハンドル。
- どちらの子もコマンド行は引用符つきの名前・空白一つ・引数 (後ろが " /child")、今のディレクトリは親のもの (実行ファイルのディレクトリで起こした親)。
- 無いファイルの runas は確認を出さずに FALSE、最後のエラー 2、hInstApp 2 (SE_ERR_FNF)、hProcess NULL (lpParameters NULL)。
- 探りの終了コードは 42 (3 回目、$p.ExitCode で見た)。出力は 2 回目と 3 回目でバイトごとに同じ。

## 特別なフォルダー (guest/folderw.golden、808、2026-12-22、体験版 35b2)

- 利用者のフォルダーは `C:\Users\<利用者>\…`。利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
- 成功した後の最後のエラーは `Lookups::after` (guest/oncefolder*.golden)。フォルダーの組ごとに、プロセスの初めの問い合わせ
  だけが 0 で、以後は ERROR_NO_TOKEN になる。
- 知らない GUID は ERROR_FILE_NOT_FOUND の HRESULT で、道筋に NULL を書いて最後のエラーを 0 にする。知らない CSIDL は
  E_INVALIDARG で、入れ物にも最後のエラーにも触れない。
- フォルダーの組と、問い合わせた後に尋ねたことになる組: 全員のデータ・Windows・System32・利用者のフォルダーはそれぞれ自分だけ。Documents・Roaming・Local は一つの組で、利用者のフォルダーの組も尋ねたことになる。LocalLow はその二つと自分。作る指定も組を尋ねたことになる。
- VerQueryValueA・W が、版の情報の子の名前と一度でも比べると、文書の組を尋ねたことになる (guest/krkrpaths.golden)。根 "\" だけの問い合わせと、子の無い版の情報への問い合わせ (guest/oncefolderq.golden) では変わらない。
