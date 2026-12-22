//! usp10 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// usp10 の、扱わない使い方。
    Usp10Case, Usp10 {
        CachesRunOut = "SCRIPT_CACHE の置き場所が尽きた",
        MissingDcWithoutCache = "空の SCRIPT_CACHE と NULL の DC",
        OtherLocale = "数字の置き換えを測っていないロケール",
        UnknownCache = "作っていない SCRIPT_CACHE",
        UnmeasuredFont = "SCRIPT_FONTPROPERTIES を測っていないフォント",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
