//! 数と通貨の書式の関数の、扱わない使い方。

sake_core::cases! {
    /// 数と通貨の書式の関数の、扱わない使い方。
    FormatCase {
        Locale = "測っていない地域の数と通貨の書式",
        AcpWithFormat = "書式と LOCALE_USE_CP_ACP の組",
        NoValue = "値の番地が 0",
        LongText = "長すぎる値か名前か記号",
        Buffer = "負の大きさか、大きさのある NULL の入れ物",
        NarrowFormat = "A 版の書式の指定",
        CodePage = "932 と 1252 でないコードページの地域の A 版",
    }
}
