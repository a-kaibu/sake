//! usp10 の関数が止める、扱わない使い方。

sake::cases! {
    /// usp10 の、扱わない使い方。
    Usp10Case {
        CachesRunOut = "SCRIPT_CACHE の置き場所が尽きた",
        MissingDcWithoutCache = "空の SCRIPT_CACHE と NULL の DC",
        OtherItemSettings = "測っていない SCRIPT_CONTROL と SCRIPT_STATE",
        OtherLocale = "数字の置き換えを測っていないロケール",
        UndecidedItemRoom = "Windows の途中の区切りの数で足りるかの決まる SCRIPT_ITEM の数",
        UnknownCache = "作っていない SCRIPT_CACHE",
        UnmeasuredCharacter = "種類を測っていない文字",
        UnmeasuredFont = "SCRIPT_FONTPROPERTIES を測っていないフォント",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
