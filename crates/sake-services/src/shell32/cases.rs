//! shell32 の関数が止める、扱わない使い方。

sake::cases! {
    /// shell32 の、扱わない使い方。
    Shell32Case {
        CreateFlag = "作る指定",
        DragNoWindow = "ウィンドウでないハンドルへの DragAcceptFiles (Windows で測っていない)",
        ExtractIconFile = "在るが、測った imageres.dll でも実行ファイル自身でもないファイルの ExtractIconA (Windows で測っていない)",
        ExtractIconIndex = "imageres.dll の -3 と -31999、実行ファイル自身の 0 (Windows で測った番号) でない番号の ExtractIconA",
        ExtractIconNone = "アイコンの組の無い実行ファイルの ExtractIconA",
        FolderFlags = "測った旗 (CREATE) と道筋の種類 (0 から 2) でないフォルダーの問い合わせ",
        FolderToken = "NULL でないトークンのフォルダーの問い合わせ",
        ForeignItemList = "sake が作っていない ITEMIDLIST",
        HeapExhausted = "答えのブロックを取れないヒープ",
        IconHandlesExhausted = "尽きたアイコンのハンドル",
        MissingWithoutVerb = "動詞 NULL で無いファイルを起こす ShellExecuteExA (Windows で測っていない)",
        RootDirectory = "根だけの道筋の SHCreateDirectory (Windows で測っていない)",
        OwnedFailure = "持ち主のウィンドウがある SHCreateDirectory の失敗 (知らせる窓を測っていない)",
        UnmeasuredExecute = "測った形 (cbSize 60、fMask 0x800540、hwnd・ディレクトリ・クラス・ITEMIDLIST なし、nShow 1) でない SHELLEXECUTEINFOA",
        UnmeasuredFile = "ドライブから書いた .exe でない名前か、引数の無い ShellExecuteExA (Windows で測っていない)",
        UnmeasuredFileInfo = "測った形 (ディレクトリの属性と SHGFI_ICONLOCATION、または測った在るディレクトリ) でない SHGetFileInfoA",
        UnmeasuredFolder = "道筋を測っていないフォルダー",
        UnmeasuredLocationFolder = "測った CSIDL_PERSONAL・CSIDL_APPDATA・CSIDL_LOCAL_APPDATA と測った知らない番号 0x7F でないフォルダー",
        UnmeasuredPrepare = "固定のドライブの、在るか途中の無い道筋の他か、持ち主・見る所・旗のあるか、プロセスで最初に在る道筋を渡す SHPathPrepareForWriteA (Windows で測っていない)",
        UnmeasuredVerb = "NULL でも runas でもない ShellExecuteExA の動詞 (Windows で測っていない)",
        UnreadableCommandLine = "NULL か読めないコマンド行",
        UnreadableExecuteInfo = "読めない SHELLEXECUTEINFOA",
        UnreadableExecuteText = "読めないか 32767 バイトを超える ShellExecuteExA の文字列",
        UnreadableFileInfoName = "読めないか 260 バイト以上の SHGetFileInfoA の名前",
        UnreadableFolderId = "読めないフォルダーの GUID",
        UnreadableIconFile = "読めないか 260 バイトを超えるファイルの名前",
        UnreadableItemList = "読めない ITEMIDLIST",
        UnwritableBuffer = "書けない入れ物",
        UnwritableFileInfo = "書けない SHFILEINFOA",
        UnwritableOut = "書けない出力先",
    }
}
