//! cabinet の関数が止める、扱わない使い方。

sake::cases! {
    /// cabinet の、扱わない使い方。
    CabinetCase {
        UnknownHandle = "開いていない HFDI",
        Unwritable = "書けないゲストのメモリ",
        LongName = "0x200 バイト以上の書庫の名前",
        Packed = "LZX か Quantum で圧縮したまとまり",
        Spanned = "書庫をまたぐファイル",
    }
}
