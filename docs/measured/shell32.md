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

## SHPathPrepareForWriteA (guest/pathwrite.golden、808、2026-12-22、体験版 c02c)

持ち主・見る所・旗は 0、固定のドライブ C:。3 回とも同じ、終了コード 42。

- 無い道筋は、最後の一つだけが無くても 0x80070003 で、何も作らない。最後のエラーは 3 だが、プロセスで最初の呼び出しだけは 0。
  CI の Windows Server 2025 では、二度目からの最後のエラーが機械と実行によって 3 か ERROR_MORE_DATA (0xEA) になる (guest/pathwrite.c はどちらも 3 と書く)。
- 在るフォルダー (根も、終わりの `\` のあるものも) は 0 で、最後のエラーは 0x57。

## ShellExecuteExA (guest/runas.golden、808、2026-12-21、体験版 c02c)

- SHELLEXECUTEINFOA は体験版 c02c の Inno Setup の形: cbSize 60、fMask 0x800540 (SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOZONECHECKS)、hwnd・lpDirectory NULL、nShow 1。lpFile は自分の実行ファイルの完全な道筋、lpParameters は "/child"。
- 動詞 runas: UAC の確認を出す。「はい」なら TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のハンドル (待てて、終了コードが読める)。取り消すと FALSE、最後のエラー 0x4C7 (ERROR_CANCELLED)、hInstApp 5、hProcess NULL (1 回目の測り。sake は「はい」とする)。
- 動詞 NULL: 確認を出さずに TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のハンドル。
- どちらの子もコマンド行は引用符つきの名前・空白一つ・引数 (後ろが " /child")、今のディレクトリは親のもの (実行ファイルのディレクトリで起こした親)。
- 無いファイルの runas は確認を出さずに FALSE、最後のエラー 2、hInstApp 2 (SE_ERR_FNF)、hProcess NULL (lpParameters NULL)。
- 探りの終了コードは 42 (3 回目、$p.ExitCode で見た)。出力は 2 回目と 3 回目でバイトごとに同じ。

## ShellExecuteA・W・Ex (guest/shellrun.golden、CI の windows-2025)

- 起こせると ShellExecute は 0x2A を返して最後のエラー 0。無いファイル・無いディレクトリの中の名前は 2 を返して最後のエラー 2。Ex は TRUE と hInstApp 0x2A、無ければ FALSE、最後のエラー 2、hInstApp 2、hProcess NULL (動詞 NULL でも同じ)。
- 動詞は NULL と `open` (大文字でもよい)。
- 名前は引用符で囲めて、拡張子が無ければ `.exe` を足す。子のコマンド行は `"完全な名前" 引数` で、引数が NULL でも空でも空白は残る。
- 区切りのある相対の名前は lpDirectory から、lpDirectory が無ければ今のディレクトリから読む。
- 区切りの無い名前は lpDirectory (無ければ今のディレクトリ) と `PATH`・システムのディレクトリから探す。lpDirectory があると今のディレクトリは探さず、親の実行ファイルのディレクトリはどちらでも探さない。
- lpDirectory が無い所や空なら、子の現在のディレクトリは親のもの。相対の lpDirectory は今のディレクトリから読む。
- 子の起動の情報は dwFlags 1 (STARTF_USESHOWWINDOW) で、wShowWindow は nShow (0・1・3・4・10 で確かめた)。
- 知らない窓のハンドル (0x12345) でも結果は同じ。

## ShellExecuteExA の構造体の形と旗 (guest/shellmask.golden・guest/x64shellmask.golden、CI の windows-2025)

- cbSize が 60 (x64 は 112) でなければ FALSE、最後のエラー 5、hInstApp 5。hProcess は書かない。
- fMask の 0x40・0x100・0x200・0x400・0x4000・0x8000・0x100000・0x800000・0x2000000・0x4000000 は起こせる。旗を立てていない lpIDList・lpClass・hkeyClass・dwHotKey・hIcon と hwnd に値があっても結果は同じ。
- SEE_MASK_NOCLOSEPROCESS が無ければ hProcess に NULL を書く。SEE_MASK_NOASYNC の無い SEE_MASK_ASYNCOK は、起こせても最後のエラーが 0x8000000A で、SEE_MASK_NOCLOSEPROCESS があっても hProcess は NULL。
- nShow は下位 16 ビットが子の wShowWindow になる。
- SEE_MASK_DOENVSUBST は lpFile と lpDirectory の `%名前%` を展開し、lpParameters は展開しない。
- 有る実行ファイルの sakeverb・print・edit は FALSE、最後のエラー 1155、hInstApp 31 (ShellExecuteA も 31 と 1155)。無いファイルは動詞に関わらず 2。空の動詞は NULL と同じ。
- 拡張子の無いファイルと知らない拡張子のファイルは、TRUE を返して「このファイルを開く方法」の窓を出すプロセスを残すので、ゲストには入れない (残った窓が次の実行を止めた)。

## ウィンドウのプロパティの保管所 (guest/winprops.golden、CI の windows-2025)

- SHGetPropertyStoreForWindow は CoInitialize の前でも成功し、問うたびに新しいオブジェクトを返す。NULL のウィンドウは E_INVALIDARG、IPersist は E_NOINTERFACE で出力先を NULL にする。無いウィンドウは S_OK で、最後のエラーが 1400。
- QueryInterface(IUnknown) は IPropertyStore と別のポインタを返し、参照の数は一つ。
- 値はウィンドウのもので、書いていないウィンドウの GetCount・GetAt は E_FAIL。並びは書いた順。
- 空の文字列を書くと HRESULT_FROM_WIN32(ERROR_INVALID_NAME) で、在った値は消える。VT_EMPTY を書くと消える。
- 壊したウィンドウでは値が読めず、書くと HRESULT_FROM_WIN32(1400)、Commit は S_OK。GetCount・GetAt は、そのオブジェクトが前に読んだ並びを答える。
- 最後のエラーは、新しい鍵を書くと 2、無い鍵を読むか消すと 2、在る鍵を読むと 0、空でない並びを読み直すと 6。
- 値は型を変えて覚える (PKEY_AppUserModel_ID に VT_UI4 を書くと文字列で読める。知らない鍵は S_FALSE の文字列、VT_BOOL の鍵に文字列を書くと読むと TYPE_E_TYPEMISMATCH)。sake は鍵の型の値だけを受け、他は止まる。

## 特別なフォルダー (guest/folderw.golden、808、2026-12-22、体験版 35b2)

- 利用者のフォルダーは `C:\Users\<利用者>\…`。利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
- 成功した後の最後のエラーは `Lookups::after` (guest/oncefolder*.golden)。フォルダーの組ごとに、プロセスの初めの問い合わせ
  だけが 0 で、以後は ERROR_NO_TOKEN になる。
- 知らない GUID は ERROR_FILE_NOT_FOUND の HRESULT で、道筋に NULL を書いて最後のエラーを 0 にする。知らない CSIDL は
  E_INVALIDARG で、入れ物にも最後のエラーにも触れない。
- フォルダーの組と、問い合わせた後に尋ねたことになる組: 全員のデータ・Windows・System32・利用者のフォルダーはそれぞれ自分だけ。Documents・Roaming・Local は一つの組で、利用者のフォルダーの組も尋ねたことになる。LocalLow はその二つと自分。作る指定も組を尋ねたことになる。
- VerQueryValueA・W が、版の情報の子の名前と一度でも比べると、文書の組を尋ねたことになる (guest/krkrpaths.golden)。根 "\" だけの問い合わせと、子の無い版の情報への問い合わせ (guest/oncefolderq.golden) では変わらない。
## 特別なフォルダーの道筋と ITEMIDLIST (guest/shpaths.golden・guest/shlocs.golden、CI の windows-2025)

- 道筋を返す関数の成功後の最後のエラーは、フォルダーの組の初めの問い合わせが 0、以後は 0x3F0。fCreate か CSIDL_FLAG_CREATE は 0xB7。
- ドライブの一覧 (CSIDL_DRIVES) の道筋は失敗し、最後のエラーは 0。知らない番号 0x3F・0x7F は失敗で、入れ物にも最後のエラーにも触れない。
- ITEMIDLIST の問い合わせの最後のエラーは、番号ごとの初めてが 0、以後は 0x3F0。道筋の関数の組も覚えさせるので、直後の道筋の問い合わせは 0x3F0。
- ITEMIDLIST の項目の数は、文書とドライブの一覧が 1、他はコンピューター、ドライブ、根からの部分ごとに 1 つ。
- ITEMIDLIST から引いたシステムのフォルダーは `C:\Windows\System32`、道筋の関数は `C:\Windows\system32`。
- IsUserAnAdmin は昇格していれば TRUE で、最後のエラーを変えない。

## お気に入り・ダウンロードなどの特別なフォルダー (guest/knownfolders.golden、CI の windows-2025、2026-12-31)

- 利用者のもの (お気に入り、スタートアップ、最近使ったもの、送る、ミュージック、ビデオ、ピクチャ、ダウンロード、ネットワークとプリンターのショートカット、ひな形、インターネットの一時ファイル・Cookie・履歴) と全員のミュージック・ピクチャ・ビデオは、文書と同じ組。CSIDL_COMMON_FAVORITES と CSIDL_ALTSTARTUP と CSIDL_COMMON_ALTSTARTUP は、それぞれお気に入り、スタートアップ、全員のスタートアップと同じ。
- 管理ツール (利用者と全員) と Burn は、今の道筋を初めて尋ねても ERROR_NO_TOKEN。
- 保存したゲームは自分の組で、尋ねると文書の組も覚える。C:\Windows\resources は自分だけの組。
- スタートアップと全員のスタートアップの既定の道筋は、最後の部分が `StartUp`。
- インターネット・コントロール パネル・プリンター・ごみ箱・近くのコンピューターは、SHGetFolderPath が E_FAIL と 0、ITEMIDLIST は 1・2・2・1・1 項目で道筋は FALSE。作る指定を付けても最後のエラーは変わらない (ドライブの一覧も同じ)。
- CSIDL_DESKTOP の ITEMIDLIST は項目が無く、道筋はデスクトップ。初めての問い合わせの最後のエラーは 0x7E、以後は 0x3F0、作る指定は 0xB7。
- どのフォルダーの ITEMIDLIST を引いても、文書の組を尋ねたことになる。

## ExtractIconA の番号 (guest/iconnumbers.golden・guest/iconnone.golden、CI の windows-2025、2026-12-31)

- 実行ファイル: -1 はアイコンの組の数、0 以上はディレクトリの順 (名前の組が先、番号の組が後) の組、他の負の数はその番号の資源の組。無い番号は 0。
- 自分の実行ファイルの組の数と無い番号は最後のエラーを変えず、他の実行ファイルは 0 にする。組を返すと 0x3B02。
- 資源があって組の無い実行ファイルはどの番号も 0 と ERROR_RESOURCE_TYPE_NOT_FOUND、資源の無い実行ファイルは ERROR_RESOURCE_DATA_NOT_FOUND。
- アイコンとカーソルのファイル: -1 は 1 (像が二つでも)、0 と -1 の他の負の数は最初の像のアイコン、正の数は 0。最後のエラーは 0。ビットマップのファイルも同じで、アイコンを返すと ERROR_INVALID_HANDLE。

## システムのイメージ一覧と SHGetFileInfoW (guest/sysicons.golden、CI の windows-2025)

- SHGFI_SYSICONINDEX は大きさごとに一つのイメージ一覧のハンドルを返す (大きいほうは 32×32、小さいほうは 16×16)。
- SHFILEINFOW に書くのは hIcon = 0、番号、dwAttributes = 0、szDisplayName と szTypeName の先頭の 0 だけ。
- 空の名前の問い合わせと名前の問い合わせは最後のエラーを 0 にする。ITEMIDLIST の問い合わせは最後のエラーを変えない。ただしプロセスで初めての文書の一覧は 0x12A (ERROR_TOO_MANY_POSTS)。
- SHGetSpecialFolderLocation(CSIDL_NETWORK) は S_OK で項目が 1 つ。SHGetPathFromIDListW は FALSE で空の文字列。
- 番号は拡張子で決まり、知らない拡張子は同じ絵。FILE_ATTRIBUTE_DIRECTORY があれば名前によらずフォルダー。
- 一覧の絵は Windows の版ごとに違う。こたの決定 (2026-12-27) で、この一覧の絵だけは sake の自前の簡単な絵にする。番号・大きさ・答え・最後のエラーは実機に合わせる。

## 道筋から作る項目 (guest/shellitem.golden、CI の windows-2025)

- 項目が固定のドライブ C: にあるときの値。CI の D: では、フォルダーが SFGAO_REMOVABLE を持ち、隠しのフォルダーの親が隠しの属性を答え、最後のエラーが 0 になる実行があった。PC の他の項目を作ると (IID を断るときも) 最後のエラーは ERROR_MORE_DATA。
- COM を初期化していなければ CO_E_NOTINITIALIZED。NULL の名前は E_INVALIDARG。空の名前と `::{20D04FE0-…}` は PC の項目。
- `/` を含む名前は E_INVALIDARG で最後のエラー 1008、`.`・`..` の部分と `*`、ファイルの下の名前は E_INVALIDARG で ERROR_MORE_DATA。末尾の `\` と名前の末尾の `.` は除く。大文字と小文字は区別せず、表示は記憶域の名前。
- 無いファイルは 0x80070002 で最後のエラー 2、途中が無ければ 3。ドライブの無い名前は現在のディレクトリとはつながず、同じ答え。無いドライブは 0x8007000F。
- 表示名は、登録のある種類の拡張子を隠す (測った一覧は `item/names.rs`)。フォルダーは隠さない。ドライブは "Windows (C:)"。
- 属性は拡張子の種類 (ブラウザの文書、ショートカット、圧縮フォルダー) と印で決まる。読み取り専用とシステムはファイルだけに効く。
- 親はフォルダー、ドライブ、PC、デスクトップの順で、デスクトップの親は MK_E_NOOBJECT。
- Compare は同じ項目が 0 と S_OK。違う項目の SICHINT_TEST_FILESYSPATH_IF_NOT_EQUAL は、大文字の道筋の順で S_FALSE。


## ExtractIconA の失敗する呼び方 (guest/exticon.golden、CI の windows-2025)

番号 0・1・-1 で同じ答え。

- 資源の無い実行ファイル自身: 0 と 0x714 (ERROR_RESOURCE_DATA_NOT_FOUND)。
- 空のファイル、文章のファイル、"MZ" の 2 バイトだけのファイル: 0 と 0。
- ディレクトリ ("."): 0 と 5 (ERROR_ACCESS_DENIED)。
- 16x16 のアイコンのファイル (名前が .txt でも): 番号 0 は 32x32 (32bpp) のアイコンと最後のエラー 6、番号 1 は 0 と 0、番号 -1 は 1 と 0。sake は絵のファイルをまだ受けず、実行を止める。

## SHParseDisplayName と ILCreateFromPathW (guest/parsename.golden、CI の windows-2025、2026-12-31)

- 項目は、コンピューター、C:、根からの名前の順の項目を持つ。空の名前は PC の一覧 (項目は一つ、道筋は無い)。
- 属性の出力は、問うた印と項目の印の共通部分。失敗すると出力先は NULL、属性は 0。
- 最後のエラーは、COM を初期化していないスレッドでは誤った名前が ERROR_NO_TOKEN。初期化していると SHParseDisplayName の `/` だけが
  ERROR_NO_TOKEN で、他の誤った名前と ILCreateFromPathW は ERROR_MORE_DATA。成功の SHParseDisplayName は ERROR_MORE_DATA、ILCreateFromPathW は
  ファイルとフォルダーで ERROR_INVALID_PARAMETER。無いドライブはプロセスで最初の SHParseDisplayName だけ ERROR_NO_MORE_ITEMS。

## SHBrowseForFolderA/W の従来型の窓 (guest/shbrowse.golden)

- 窓は #32770 で様式 0x14c808cc・拡張 0x10101、外形 334×345、クライアント 318×306 (テンプレートは DS_SHELLFONT の 212×188 単位)。
- 子は順に説明の Static (0x3742)、状態の Static (0x3743)、SysTreeView32 (0x3741)、OK、Cancel。
- 木の書体はダイアログの書体と同じで、項目の高さは 18。根は開いて選んでいる。
- 呼び返しは BFFM_INITIALIZED (1)、続けて根の BFFM_SELCHANGED (2)。BFFM_SETSELECTION は 0 を答える。
- OK の後は表示名が選んだフォルダーの名前、iImage が 3、最後のエラーが 0。Cancel は NULL と空の表示名で、iImage は変わらない。


## SHFileOperationA の行き先と旗 (guest/shfileop2.golden、CI の windows-2025、2026-12-31)

- 写すと移すの行き先が NULL なら、それぞれの元の場所そのものが行き先。空の並びは今のディレクトリの中。名前を変えるときはどちらも 0x73。
- 行き先の末尾の名前がワイルドカードなら、何も置かずに 0x7B。その前の行き先のディレクトリは作る。
- FOF_MULTIDESTFILES は元と行き先を前から組にする (行き先が一つでも)。並びの終わりの次の元は今のディレクトリへ行く。
- 同じ場所へは、ファイルが 0x71、ディレクトリが 0x7D。名前を避ける旗があると、写すのは新しい名前、移すのと名前を変えるのは何もせず成功する。
- 名前を避ける旗があると、ディレクトリを自分の中へ写すのは成功し、移すのは 0x85。
- 一回の呼び出しで同じ行き先を二度避けると、二度目は ` - Copy (2)` を飛ばす。名前を変えるときは ` (2)` から。
- FOF_NORECURSION・NOCOPYSECURITYATTRIBS・NO_CONNECTED_ELEMENTS・NORECURSEREPARSE・CONFIRMMOUSE は答えを変えない。
- 対応表 (FOF_WANTMAPPINGHANDLE) は避けた名前があるときだけ返り、A 版でも名前は UTF-16。

## SHGetFileInfoA の表示する名前と型の名前 (guest/shinfo.golden・guest/x64shinfo.golden、CI の windows-2025)

- SHGFI_DISPLAYNAME・SHGFI_TYPENAME は hIcon と dwAttributes に 0 を書き、iIcon は書かない。問わない方の欄は空の文字列。成功の最後のエラーは 0。
- 見るのは最後の `\` の後ろから終わりの `.` を除いた部分で、`/` では分けない。型は、初めからある拡張子はその名前、他は大文字にした拡張子と ` File`、拡張子が無ければ `File`、ディレクトリは `File folder`、根は `Local Disk`。
- 表示する名前は、型の登録のある拡張子を隠す (`.dll`・`.sys` のように隠さないものもある)。在るものは在る名前の大文字と小文字で答える。
- 何も問わない呼び出しは 1 と ERROR_INVALID_PARAMETER で、hIcon 0 と空の二つの名前を書く。
- 無いものは 0 で、何も書かない。最後のエラーは 2 (途中のディレクトリが無ければ 3)。
- 利用者が登録した拡張子は、型のキーがあれば隠し (`AlwaysShowExt` があれば隠さない)、型の名前が無ければ「拡張子 File」。sake は Software\Classes の下のキーを作らせないので、ゲストは種類を登録できない。
- 一覧の番号 (SHGFI_SYSICONINDEX) の測り: テキスト 0x32、ディレクトリ 3、知らない拡張子 0。
- 実行形式の種類 (SHGFI_EXETYPE): コンソールの PE は 0x4550、ウィンドウの PE は 0x0a004550、PE でないものは 0 (最後のエラーは変えない)、無いものは 0 と 2。


## SHGetFileInfoA の属性 (guest/shattr.golden・guest/x64shattr.golden、CI の windows-2025、C: の上)

- SHGFI_ATTRIBUTES は、在るものの SFGAO を書き、hIcon 0 と、問わない名前の欄に空を書く。空の名前は今のディレクトリ。無いものは 0 で何も書かない (2、途中が無ければ 3)。成功の最後のエラーは実行ごとに違う (0、0xea、0x12a)。
- ファイルは 0x40400177。読み取り専用は 0x40000、隠しは 0x188000、システムは 0x1000 を足す。lnk・url・pif・website は LINK、zip・cab・7z・rar・tar・gz・tgz・bz2・tbz2・xz・txz・zst・tzst は FOLDER と BROWSABLE を足す。library-ms は 0xf8c0007f、search-ms は 0xf8c00077。
- ディレクトリは 0x7080017f で、隠しのときだけ 0x188000 を足す (読み取り専用とシステムは足さない)。隠しでないディレクトリか書庫のファイルを持てば 0x80000000 を足す。ドライブの根は CANMOVE と CANDELETE が無い (0xf080015d)。
- SHGFI_USEFILEATTRIBUTES と SHGFI_ATTRIBUTES だけの呼び出しは 1 で属性 0、最後のエラーは 2。表示名か型の名前も問えば最後のエラーは 0。
- SHGFI_ATTR_SPECIFIED (問う組を dwAttributes で指定する) の答え: 組 0 は 0。他は、拡張子に依らない 0x40000145 (ディレクトリは 0x7080014d、書庫は 0x60000145) と、全ての組の中の問うた立つ所。ただし書庫は問う組が 0x40 か 0x40000000 だけなら FOLDER が無く、問う組が 0x80000 (隠し) だけで隠しでないものは 0。sake はこの旗を `Unsupported` にする。

## SHGetFileInfoA の実行形式の種類 (guest/shexe.golden)

- 拡張子が先に決める (大文字と小文字は区別しない)。`.bat` と `.cmd` はファイルを読まずに `PE` (0x4550)、`.com` は読まずに `MZ` (0x5A4D) を返し、無いファイルやディレクトリでも同じで、最後のエラーは変えない。`.exe` 以外の他の名前は 0 で、最後のエラーは変えない。
- `.exe` は開けなければ 0 と開くときのエラー (無い 2、ディレクトリ 5、共有できない 32)。空は 0 と 1006。64 バイト未満は 0 と 5。MZ で始まらなければ 0 と 0。
- MZ の `e_lfanew` が負なら `MZ` と 0、ファイルの外なら `MZ` と 5。
- `PE\0\0` は IMAGE_NT_HEADERS32 の大きさ (0xF8) を読み切れなければ `MZ` と 5 (64 ビットも同じ大きさ)。GUI サブシステムは下の語が `PE`、上の語がサブシステムの版 (主版が上のバイト)。他のサブシステムは版を付けない。DLL の印と機械の種類は見ない。
- `NE` は 64 バイトのヘッダーを読み切れなければ `MZ` と 5。対象 OS が 0 か 2 なら下の語が `NE`、上の語が求める Windows の版。他の対象は `MZ`。
- 答えが 0 でなければ hIcon、表示する名前、型の名前の欄に呼び出しのたびに違う値が書かれる。sake は 0 と空を書く。
- SHGFI_EXETYPE に表示名と型の名前を足すと、実行形式の種類は答えず、表示名と型の名前だけを答える。SHGFI_USEFILEATTRIBUTES を足すと何も問わない呼び出しと同じになる。

## 特別なフォルダーの問い合わせの旗 (guest/folderflags.golden)

- SHGetFolderPath と SHGetSpecialFolderPath と ITEMIDLIST の関数は、CSIDL の 0x100・0x200・0x400・0x1000・0x2000・0x4000 の旗で答えを変えない。CSIDL_FLAG_CREATE に CSIDL_FLAG_DONT_VERIFY (0x4000) を足すと作る指定にならない。
- SHGetKnownFolderPath は 0x1・0x100・0x1000・0x2000・0x4000・0x10000 以上の旗で答えを変えない。KF_FLAG_CREATE は KF_FLAG_DONT_VERIFY があっても作る指定で、KF_FLAG_DEFAULT_PATH は既定の道筋。
- SHGetFolderPath の道筋の種類 2 と 3 は 0 と同じ。SHGetFolderLocation の予約の値 2 は 0 と同じ。
- ITEMIDLIST の関数の作る指定は、プロセスでその番号の初めての問い合わせなら最後のエラーが 0、以後は ERROR_ALREADY_EXISTS。
- PER_USER_INIT (0x800) は呼び出しの順で最後のエラーが変わり、フォルダーごとに違う。ITEMIDLIST の関数の CSIDL_FLAG_NO_ALIAS (0x1000) は文書のフォルダーを別の一覧にする。この二つは名前を付けて止める。

## ウィンドウでないハンドルへの DragAcceptFiles (guest/dragbad.golden)

- NULL、破棄した窓、使われていない値、HWND_BROADCAST、HWND_MESSAGE はどれも、下ろすときも立てるときも ERROR_INVALID_WINDOW_HANDLE (1400) を残す。

## SHFileOperation の開いているファイルの衝突 (guest/shlocked.golden、CI の windows-2025)

- 元や中のファイルを FILE_SHARE_DELETE なしで開いていると、消す・写す・移す・名前を変えるは 0x20 で、fAnyOperationsAborted は 0。順に処理して最初の衝突で止まり、前に済んだ分は戻さない (ディレクトリを写すと、作ったディレクトリは残る)。
- 写し先のファイルを開いていれば 0x7C、移す先か名前を変える先のファイルを開いていれば 0x78。
- 元を読みの共有で開いていれば写せる。

## SHPathPrepareForWriteA の旗 (guest/shprepare.golden、CI の windows-2025)

- IGNOREFILENAME (4) は最後の `\` より後を除いてから扱い、ドライブの根の `\` は残す。DIRCREATE (1) は無いフォルダーを途中も作る。NOWRITECHECK (8) と持ち主は答えを変えない。
- 空は S_OK と ERROR_PATH_NOT_FOUND、在るフォルダーと作ったフォルダーは S_OK と ERROR_INVALID_PARAMETER、ファイルは 0x8007010b、使えない名前は 0x8007007b。
- 無い道筋と相対の道筋は 0x80070003 (作らない)。プロセスで最初のその失敗だけ最後のエラーが 0。

## 通知領域のアイコン

guest/trayicon・x64trayicon。`Shell_NotifyIconA`・`W` と `Shell_NotifyIconGetRect`。

- アイコンは `NIF_GUID` があれば GUID、無ければウィンドウと番号で区別する。GUID で登録したアイコンは番号では引けない。
- `NIM_ADD` は在るウィンドウ (デスクトップと他のウィンドウも) と登録の無い鍵で成る。`NIM_MODIFY`・`NIM_DELETE`・`NIM_SETFOCUS`・`NIM_SETVERSION` は登録した鍵で成り、ウィンドウを壊した後も残る。
- 版は 0・3・4 が成り、9 は失敗。指図 5 は失敗。大きさの欄は 0・1・5000 でも受ける。
- 成ると最後のエラーは 0、失敗は 0x80004005。データが NULL なら 87。
- `Shell_NotifyIconGetRect` は HRESULT を返して最後のエラーを変えない: NULL の識別子は 0x80004003、大きさ 0 は 0x80070057、登録の無いアイコンは 0x80004005。

## プロセスの AppUserModelID

guest/appmodel・x64appmodel。

- `SetCurrentProcessExplicitAppUserModelID` は 127 字までを受け、NULL と 128 字以上は 0x80070057。空の文字列は決めていない状態にする。
- `GetCurrentProcessExplicitAppUserModelID` は決めた ID をタスクのメモリに写して S_OK、決めていなければ NULL を書いて 0x80004005。出力先が NULL ならプロセスが落ちる。
- どちらも最後のエラーを変えない。
