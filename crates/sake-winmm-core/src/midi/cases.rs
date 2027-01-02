//! midiOut の、扱わない使い方。

sake_core::cases! {
    /// midiOut の関数の、扱わない使い方。
    MidiCase {
        ClosedHandleMessage = "開いていない装置への midiOutMessage",
        DeviceNumberAsHandle = "0 の他の装置の番号を装置として渡す",
        LongDataTooLarge = "大きすぎる長いメッセージ",
        MidiHeaderSize = "17 から 63 バイトの MIDIHDR",
        OtherDriverMessage = "測っていない midiOutMessage の知らせ",
        UnreadableMidiData = "読めない長いメッセージ",
        UnreadableMidiHeader = "読めない MIDIHDR",
        UnwritableMidiCaps = "書けない MIDIOUTCAPS",
        UnwritableMidiHeader = "書けない MIDIHDR",
        UnwritableMidiResult = "書けない midiOut の出力先",
    }
}
