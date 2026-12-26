//! usp10 の関数が止める、扱わない使い方。

sake::cases! {
    /// usp10 の、扱わない使い方。
    Usp10Case {
        CachesRunOut = "SCRIPT_CACHE の置き場所が尽きた",
        MissingDcWithoutCache = "空の SCRIPT_CACHE と NULL の DC",
        OtherAnalysis = "測っていない SCRIPT_ANALYSIS のビット",
        OtherItemSettings = "測っていない SCRIPT_CONTROL と SCRIPT_STATE",
        OtherJustification = "字と空白の他の割り振りの SCRIPT_VISATTR",
        OtherLocale = "数字の置き換えを測っていないロケール",
        OtherScript = "文字と違う、測っていない文字の種類",
        TooWide = "32 ビットに収まらない幅",
        UndecidedItemRoom = "Windows の途中の区切りの数で足りるかの決まる SCRIPT_ITEM の数",
        UnknownCache = "作っていない SCRIPT_CACHE",
        UnknownFont = "フォントの分からない DC",
        UnmeasuredCharacter = "種類を測っていない文字",
        UnmeasuredClusters = "測っていない塊と進みの並び",
        UnmeasuredFont = "SCRIPT_FONTPROPERTIES を測っていないフォント",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
