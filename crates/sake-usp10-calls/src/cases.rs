//! usp10 の関数が止める、扱わない使い方。

sake_core::cases! {
    /// usp10 の、扱わない使い方。
    Usp10Case {
        CachesRunOut = "SCRIPT_CACHE の置き場所が尽きた",
        FallbackFont = "書体に無い字を別の書体で描く文字列",
        MissingDcWithoutCache = "空の SCRIPT_CACHE と NULL の DC",
        MovedGlyphs = "0 でないずらしのある描画",
        OtherAnalysis = "測っていない SCRIPT_ANALYSIS のビット",
        OtherCacheFont = "SCRIPT_CACHE と違うフォントの DC への描画",
        OtherCharset = "Unicode と ASCII の他の文字列",
        OtherDrawOptions = "測っていない描画の選択肢と矩形",
        OtherItemSettings = "測っていない SCRIPT_CONTROL と SCRIPT_STATE",
        OtherJustification = "字と空白の他の割り振りの SCRIPT_VISATTR",
        OtherLocale = "数字の置き換えを測っていないロケール",
        OtherScript = "文字と違う、測っていない文字の種類",
        OtherStringFlags = "測っていない ScriptStringAnalyse の印",
        OtherStringLayout = "進みと並びと双方向の種類を渡した ScriptStringAnalyse",
        StringWithoutGlyphs = "グリフを求めていない SCRIPT_STRING_ANALYSIS",
        StringsRunOut = "SCRIPT_STRING_ANALYSIS の置き場所が尽きた",
        TooWide = "32 ビットに収まらない幅",
        UndecidedItemRoom = "Windows の途中の区切りの数で足りるかの決まる SCRIPT_ITEM の数",
        UnknownCache = "作っていない SCRIPT_CACHE",
        UnknownFont = "フォントの分からない DC",
        UnknownString = "作っていない SCRIPT_STRING_ANALYSIS",
        UnmeasuredCharacter = "種類を測っていない文字",
        UnmeasuredClusters = "測っていない塊と進みの並び",
        UnmeasuredFont = "SCRIPT_FONTPROPERTIES を測っていないフォント",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
