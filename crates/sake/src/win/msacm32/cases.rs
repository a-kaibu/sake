//! msacm32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// msacm32 の、扱わない使い方。
    Msacm32Case, Msacm32 {
        DriversRunOut = "HACMDRIVER の値が尽きた",
        OtherCodec = "ADPCM の他の圧縮の形式",
        StreamsRunOut = "HACMSTREAM の値が尽きた",
        SuggestedShape = "標準でない元の形式からの勧め",
        UnmeasuredText = "既定のコードページに直せない説明の文字列",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
