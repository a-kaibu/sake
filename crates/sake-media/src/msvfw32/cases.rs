//! msvfw32 の関数が止める、扱わない使い方。

sake::cases! {
    /// msvfw32 の、扱わない使い方。
    Msvfw32Case {
        OtherDrawFlags = "DrawDibDraw の 0 の他の旗",
        OtherDrawForm = "測っていない形の DrawDibDraw (32 ビットの等倍の他)",
        UnreadableHeader = "読めない BITMAPINFOHEADER",
        UnknownDrawDib = "DrawDibOpen が返していない HDRAWDIB",
    }
}
