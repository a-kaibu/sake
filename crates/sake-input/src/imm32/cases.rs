//! imm32 の関数が止める、扱わない使い方。

sake::cases! {
    /// imm32 の、扱わない使い方。
    Imm32Case {
        MissingWindow = "無いウィンドウ",
        NullStatusOut = "方式を書く番地が NULL の ImmGetConversionStatus",
        OtherThreadsWindow = "他のスレッドのウィンドウ",
        WesternCompositionFont = "1252 の Windows の ImmSetCompositionFontA",
        UnknownContext = "既定の入力文脈の他の入力文脈 (ImmCreateContext は扱わない)",
        UnmeasuredNullWindow = "NULL のウィンドウに入力文脈を付ける",
        ContextsRunOut = "入力文脈の番号が尽きた",
    }
}
