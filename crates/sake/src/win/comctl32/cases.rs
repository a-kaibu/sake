//! comctl32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// comctl32 の、扱わない使い方。
    Comctl32Case, Comctl32 {
        FlatWithoutVersion6 = "コモンコントロール版 6 を求める manifest の無い実行ファイルの平らなスクロールバー",
        NullStream = "NULL の IStream からの ImageList_Read",
        NullSizeOut = "ImageList_GetIconSize の NULL の出力先",
        OtherListHead = "0x10FF・0x21・0x20 の他の印か、大きさか持てる数が 0 の画像の並びの見出し",
        StripShape = "見出しと違う大きさか、測っていないビット数と色の数の、画像の並びの帯",
        UnknownList = "NULL の並びの ImageList_GetImageInfo と、並びでないハンドル",
        RepeatedLaterClasses = "ICC_* のビット 8 から 13 の二度目の登録",
    }
}
