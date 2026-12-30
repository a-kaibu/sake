//! 開いた装置の関数の、扱わない使い方。

sake_core::cases! {
    /// waveOut の装置の関数の、扱わない使い方。
    WaveCase {
        BufferUnreadableBeforePlay = "鳴らす前に読めなくなったバッファ",
        LengthNotFrameMultiple = "フレームの倍数でない長さ",
        MmTimeTooSmall = "MMTIME より小さい大きさ",
        OtherTimeUnit = "TIME_MS・TIME_BYTES・TIME_SAMPLES 以外の単位",
        ResendQueuedBuffer = "列にあるバッファをもう一度送る",
        UnreadableMmTime = "読めない MMTIME",
        UnreadableWaveHeader = "読めない WAVEHDR",
        UnwritableMmTime = "書けない MMTIME",
        UnwritableWaveHeader = "書けない WAVEHDR",
        WaveHeaderTooSmall = "WAVEHDR より小さい大きさ",
        WaveHeaderUnreadableBeforeReturn = "返す前に読めなくなった WAVEHDR",
    }
}
