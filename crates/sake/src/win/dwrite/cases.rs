//! dwrite の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dwrite の、扱わない使い方。
    DwriteCase, Dwrite {
        GuestCollection = "ゲストの IDWriteFontCollection を渡す CreateTextFormat",
        GuestFallback = "ゲストの IDWriteFontFallback を据える SetFontFallback",
        GuestTrimmingSign = "ゲストの IDWriteInlineObject を据える SetTrimming",
        LongString = "0x100000 単位までに終わらない文字列",
        NotObject = "その方法を持つ DirectWrite のオブジェクトでないポインタ",
        NullNameBuffer = "名前の写し先が NULL (Windows は __fastfail でプロセスを終える)",
    }
}
