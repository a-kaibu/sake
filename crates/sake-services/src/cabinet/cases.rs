//! cabinet の関数が止める、扱わない使い方。

sake::cases! {
    /// cabinet の、扱わない使い方。
    CabinetCase {
        UnknownHandle = "開いていない HFDI",
        Unwritable = "書けない ERF か FDICABINETINFO",
    }
}
