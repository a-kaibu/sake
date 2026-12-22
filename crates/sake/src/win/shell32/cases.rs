//! shell32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shell32 の、扱わない使い方。
    Shell32Case, Shell32 {
        CreateFlag = "作る指定",
        ForeignItemList = "sake が作っていない ITEMIDLIST",
        DragNoWindow = "ウィンドウでないハンドルへの DragAcceptFiles (Windows で測っていない)",
        ExtractIconFile = "実行ファイルのパスでないファイルからの ExtractIconA",
        ExtractIconIndex = "0 でない番号の ExtractIconA",
        ExtractIconNone = "アイコンの組の無い実行ファイルの ExtractIconA",
        FolderFlags = "測った旗 (CREATE) と道筋の種類 (0 から 2) でないフォルダーの問い合わせ",
        FolderToken = "NULL でないトークンのフォルダーの問い合わせ",
        HeapExhausted = "答えのブロックを取れないヒープ",
        IconHandlesExhausted = "尽きたアイコンのハンドル",
        MissingWithoutVerb = "動詞 NULL で無いファイルを起こす ShellExecuteExA (Windows で測っていない)",
        UnmeasuredExecute = "測った形 (cbSize 60、fMask 0x800540、hwnd・ディレクトリ・クラス・ITEMIDLIST なし、nShow 1) でない SHELLEXECUTEINFOA",
        UnmeasuredFile = "ドライブから書いた .exe でない名前か、引数の無い ShellExecuteExA (Windows で測っていない)",
        UnmeasuredVerb = "NULL でも runas でもない ShellExecuteExA の動詞 (Windows で測っていない)",
        UnmeasuredFolder = "道筋を測っていないフォルダー",
        UnmeasuredLocationFolder = "測った CSIDL_PERSONAL・CSIDL_APPDATA・CSIDL_LOCAL_APPDATA と測った知らない番号 0x7F でないフォルダー",
        UnreadableCommandLine = "NULL か読めないコマンド行",
        UnreadableIconFile = "読めないか 260 バイトを超えるファイルの名前",
        UnreadableExecuteInfo = "読めない SHELLEXECUTEINFOA",
        UnreadableExecuteText = "読めないか 32767 バイトを超える ShellExecuteExA の文字列",
        UnreadableFolderId = "読めないフォルダーの GUID",
        UnreadableItemList = "読めない ITEMIDLIST",
        UnwritableBuffer = "書けない入れ物",
        UnwritableExecuteInfo = "書けない SHELLEXECUTEINFOA",
        UnwritableOut = "書けない出力先",
    }
}
