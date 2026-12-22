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
        HeapExhausted = "ITEMIDLIST のブロックを取れないヒープ",
        IconHandlesExhausted = "尽きたアイコンのハンドル",
        UnmeasuredFolder = "測った CSIDL_PERSONAL・CSIDL_APPDATA でないフォルダー",
        UnmeasuredLocationFolder = "測った CSIDL_PERSONAL・CSIDL_APPDATA・CSIDL_LOCAL_APPDATA と測った知らない番号 0x7F でないフォルダー",
        UnreadableIconFile = "読めないか 260 バイトを超えるファイルの名前",
        UnreadableItemList = "読めない ITEMIDLIST",
        UnwritableBuffer = "書けない入れ物",
        UnwritableOut = "書けない出力先",
    }
}
