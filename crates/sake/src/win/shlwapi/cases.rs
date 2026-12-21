//! shlwapi の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shlwapi の、扱わない使い方。
    ShlwapiCase, Shlwapi {
        AutoCompleteWithCom = "COM を初期化したスレッドの SHAutoComplete (自動補完のオブジェクトを作る)",
        UnmeasuredAutoCompleteFlags = "SHACF_FILESYS_ONLY の他の旗の SHAutoComplete",
        UnmeasuredAutoCompleteWindow = "Edit のコントロールでないウィンドウの SHAutoComplete",
    }
}
