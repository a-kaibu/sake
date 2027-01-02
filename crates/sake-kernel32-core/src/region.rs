//! 国と表示言語、DEP の方針の関数の、扱わない使い方。

sake_core::cases! {
    /// 国と表示言語、DEP の方針の関数の、扱わない使い方。
    RegionCase {
        GeoClassUnmeasured = "測っていない GetUserGeoID の種類",
        GeoIdUnmeasured = "米国と日本の他の国の GetGeoInfo",
        GeoTypeUnmeasured = "測っていない GetGeoInfo の種類",
        GeoLanguageUnmeasured = "言語を指定した GetGeoInfo と、日本語版の言語で変わる値",
        GeoBufferUnmeasured = "入れ物と大きさの片方だけが 0 の GetGeoInfo",
        LanguageFlagsUnmeasured = "測っていない表示言語の一覧の旗",
        LanguageNeutralUnmeasured = "中立の言語を測っていない表示言語",
        LanguageNullBuffer = "大きさのある NULL の表示言語の入れ物",
        LanguageListTooLong = "長すぎる表示言語の一覧",
        DepWithoutNxCompat = "NX_COMPAT の印の無い実行ファイルの DEP の方針",
        DepOtherProcess = "他のプロセスの DEP の方針",
    }
}
