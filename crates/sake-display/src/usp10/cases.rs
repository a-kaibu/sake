//! usp10 の関数が止める、扱わない使い方。

sake::cases! {
    /// usp10 の、扱わない使い方。
    Usp10Case {
        CachesRunOut = "SCRIPT_CACHE の置き場所が尽きた",
        MissingDcWithoutCache = "空の SCRIPT_CACHE と NULL の DC",
        OtherLocale = "数字の置き換えを測っていないロケール",
        UnknownCache = "作っていない SCRIPT_CACHE",
        UnmeasuredFont = "SCRIPT_FONTPROPERTIES を測っていないフォント",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
