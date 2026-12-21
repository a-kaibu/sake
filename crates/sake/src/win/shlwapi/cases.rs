//! shlwapi の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shlwapi の、扱わない使い方。
    ShlwapiCase, Shlwapi {
        AutoCompleteWithCom = "COM を初期化したスレッドの SHAutoComplete (自動補完のオブジェクトを作る)",
        LongPath = "MAX_PATH (260 単位) を超える文字列のパスの関数",
        UnmeasuredFirstAnsiPathCall = "プロセスで初めての A のパスの関数が PathRemoveFileSpecA でない (W の後も含む) 空でない文字列の呼び出し",
        UnmeasuredVerbatimUnc = "大文字でない \\\\?\\UNC\\ で始まるパスの PathCanonicalizeW",
        UnmeasuredNullPath = "NULL の文字列のパスの関数 (と NULL の拡張子の PathRenameExtension)",
        UnreadablePath = "読めない文字列のパスの関数",
        UnwritablePath = "書き換えられない文字列のパスの関数",
        UnmeasuredAutoCompleteFlags = "SHACF_FILESYS_ONLY の他の旗の SHAutoComplete",
        UnmeasuredAutoCompleteWindow = "Edit のコントロールでないウィンドウの SHAutoComplete",
    }
}
