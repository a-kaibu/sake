//! dwrite の関数が止める、扱わない使い方。

sake::cases! {
    /// dwrite の、扱わない使い方。
    DwriteCase {
        AbsentLayoutFamily = "集まりに無い家族のレイアウトの寸法",
        AbsentFontFile = "機械に無い書体のファイルの中身 (文字の対応・表・輪郭・情報の文字列)",
        BackwardText = "右から書く文字か向きの印のあるレイアウトの寸法と、右から読むレイアウトの、字の並びの中の記号と字より前の数字",
        BrokenFontFile = "読めないか、読み方を測っていない書体のファイル",
        ColorFont = "色の表を持つ書体の字の並びを色の層に分ける TranslateColorGlyphRun",
        EmptyFamily = "書体の無い家族",
        GdiLayout = "GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の寸法",
        GuestCollection = "ゲストの IDWriteFontCollection を渡す CreateTextFormat",
        GuestFallback = "ゲストの IDWriteFontFallback を据える SetFontFallback",
        GuestTrimmingSign = "ゲストの IDWriteInlineObject を据える SetTrimming",
        GuestTypography = "ゲストの活字の特徴 (IDWriteTypography) を据えること",
        InlineObject = "行の中のオブジェクト (IDWriteInlineObject) のある範囲の寸法",
        JustifiedTrim = "両端揃えの行を切り詰めるレイアウトの寸法",
        LongString = "0x100000 単位までに終わらない文字列",
        LooseContour = "初めと終わりの点が共に制御点の輪郭",
        NotObject = "その方法を持つ DirectWrite のオブジェクトでないポインタ",
        NullNameBuffer = "名前の写し先が NULL (Windows は __fastfail でプロセスを終える)",
        OpticalLayout = "字の余白を除いて揃える (SetOpticalAlignment) レイアウトの寸法",
        StrangeFace = "集まりに無い書体の実体を渡す GetFontFromFontFace",
        StrangeStretch = "両端揃えの行の中の、広がり方が一つの字の縁の決まりに合わない文字",
        StrangeSource = "公開されていないインターフェイスの照会に応じるか、長さ 0 の読める文字列か地域を答える IDWriteTextAnalysisSource",
        StrangeLanguage = "英語 (米国) と日本語の他の言語の情報の文字列",
        TrimmedDrawing = "切り詰めた行のあるレイアウトを描くこと",
        UncoveredCharacter = "どの書体も持たない文字のあるレイアウトの寸法",
        UnsettledMark = "用字系の決まる文字の無い段落に、書体が結合する記号とするグリフのあるレイアウトの寸法",
        VerticalLayout = "縦書きのレイアウトの寸法",
    }
}
