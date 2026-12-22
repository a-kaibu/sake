//! shell32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shell32 の、扱わない使い方。
    Shell32Case, Shell32 {
        CreateFlag = "作る指定",
        DragNoWindow = "ウィンドウでないハンドルへの DragAcceptFiles (Windows で測っていない)",
        ExtractIconFile = "在るが、測った imageres.dll でも実行ファイル自身でもないファイルの ExtractIconA (Windows で測っていない)",
        ExtractIconIndex = "imageres.dll の -3 と -31999、実行ファイル自身の 0 (Windows で測った番号) でない番号の ExtractIconA",
        ExtractIconNone = "アイコンの組の無い実行ファイルの ExtractIconA",
        FolderToken = "SHGetFolderPathW に渡したアクセス トークン (Windows で測っていない)",
        ForeignItemList = "sake が作っていない ITEMIDLIST",
        HeapExhausted = "ITEMIDLIST のブロックを取れないヒープ",
        IconHandlesExhausted = "尽きたアイコンのハンドル",
        MissingWithoutVerb = "動詞 NULL で無いファイルを起こす ShellExecuteExA (Windows で測っていない)",
        UnmeasuredExecute = "測った形 (cbSize 60、fMask 0x800540、hwnd・ディレクトリ・クラス・ITEMIDLIST なし、nShow 1) でない SHELLEXECUTEINFOA",
        UnmeasuredFile = "ドライブから書いた .exe でない名前か、引数の無い ShellExecuteExA (Windows で測っていない)",
        UnmeasuredFileInfo = "測った形 (ディレクトリの属性と SHGFI_ICONLOCATION、または測った在るディレクトリ) でない SHGetFileInfoA",
        UnmeasuredFolder = "測っていないフォルダー",
        UnmeasuredFolderFlags = "測っていない旗の SHGetFolderPathW",
        UnmeasuredLocationFolder = "測った CSIDL_PERSONAL・CSIDL_APPDATA・CSIDL_LOCAL_APPDATA と測った知らない番号 0x7F でないフォルダー",
        UnmeasuredVerb = "NULL でも runas でもない ShellExecuteExA の動詞 (Windows で測っていない)",
        UnreadableExecuteInfo = "読めない SHELLEXECUTEINFOA",
        UnreadableExecuteText = "読めないか 32767 バイトを超える ShellExecuteExA の文字列",
        UnreadableFileInfoName = "読めないか 260 バイト以上の SHGetFileInfoA の名前",
        UnreadableIconFile = "読めないか 260 バイト以上の ExtractIconA の名前",
        UnreadableItemList = "読めない ITEMIDLIST",
        UnwritableBuffer = "書けない入れ物",
        UnwritableExecuteInfo = "書けない SHELLEXECUTEINFOA",
        UnwritableFileInfo = "書けない SHFILEINFOA",
        UnwritableOut = "書けない出力先",
    }
}
