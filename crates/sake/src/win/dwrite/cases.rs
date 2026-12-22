//! dwrite の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dwrite の、扱わない使い方。
    DwriteCase, Dwrite {
        AbsentFontFile = "機械に無い書体のファイルの中身 (文字の対応・表・輪郭・情報の文字列)",
        BrokenFontFile = "読めないか、読み方を測っていない書体のファイル",
        EmptyFamily = "書体の無い家族",
        FontElsewhere = "システムの書体の置き場所 (C:\\WINDOWS\\FONTS) の外の書体のファイルの鍵",
        GuestCollection = "ゲストの IDWriteFontCollection を渡す CreateTextFormat",
        GuestFallback = "ゲストの IDWriteFontFallback を据える SetFontFallback",
        GuestTrimmingSign = "ゲストの IDWriteInlineObject を据える SetTrimming",
        JapaneseFonts = "日本語版 Windows の書体の集まり (並びを表に入れていない)",
        LongString = "0x100000 単位までに終わらない文字列",
        LooseContour = "初めと終わりの点が共に制御点の輪郭",
        NotObject = "その方法を持つ DirectWrite のオブジェクトでないポインタ",
        NullNameBuffer = "名前の写し先が NULL (Windows は __fastfail でプロセスを終える)",
        SingleFontFile = "一つの書体だけのファイルの Analyze",
        StrangeFace = "集まりに無い書体の実体を渡す GetFontFromFontFace",
        StrangeKey = "読めない鍵を渡す GetFilePathFromKey と GetLastWriteTimeFromKey",
        StrangeLanguage = "英語 (米国) と日本語の他の言語の情報の文字列",
        Transform = "行列を渡す GetGdiCompatibleMetrics",
    }
}
