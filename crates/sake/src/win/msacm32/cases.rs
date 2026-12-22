//! msacm32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// msacm32 の、扱わない使い方。
    Msacm32Case, Msacm32 {
        CallFlags = "測っていない旗",
        DecodeToEightBits = "ADPCM から 8 ビットの PCM への変換",
        DriversRunOut = "HACMDRIVER の値が尽きた",
        EmptyTarget = "大きさが 0 の出力先の用意",
        EncodeAdpcm = "PCM から ADPCM への変換",
        MetricObject = "駆動部か流れを渡した問い",
        OtherAverage = "平均のバイト数だけが標準と違う Microsoft ADPCM",
        OtherCodec = "ADPCM の他の圧縮の形式",
        StreamCallback = "流れの知らせの受け手",
        StreamDriver = "駆動部を決めた流れか勧め",
        StreamFilter = "流れのフィルター",
        StreamsRunOut = "HACMSTREAM の値が尽きた",
        StructSize = "測っていない構造体の大きさ",
        SuggestedShape = "測っていない欄を決めた勧め",
        UnknownDriver = "渡していない HACMDRIVERID か HACMDRIVER",
        UnknownStream = "渡していないか閉じた HACMSTREAM",
        UnmeasuredMetric = "測っていない acmMetrics の問い",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
