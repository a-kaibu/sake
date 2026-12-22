//! msvfw32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// msvfw32 の、扱わない使い方。
    Msvfw32Case, Msvfw32 {
        OtherDrawFlags = "DrawDibDraw の 0 の他の旗",
        OtherDrawForm = "測っていない形の DrawDibDraw (32 ビットの等倍の他)",
        UnreadableHeader = "読めない BITMAPINFOHEADER",
        UnknownDrawDib = "DrawDibOpen が返していない HDRAWDIB",
    }
}
