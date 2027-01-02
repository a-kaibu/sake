//! 録音の関数の、扱わない使い方。

sake_core::cases! {
    /// waveIn と midiIn の関数の、扱わない使い方。
    RecordCase {
        UnreadableInputHeader = "読めない録音のヘッダ",
        UnwritableInputCaps = "書けない録音の装置の能力",
        UnwritableInputHeader = "書けない録音のヘッダ",
        UnwritableInputHandle = "書けない録音のハンドルの出力先",
    }
}
