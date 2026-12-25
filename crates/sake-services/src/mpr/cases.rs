//! mpr の関数が止める、扱わない使い方。

sake::cases! {
    /// mpr の、扱わない使い方。
    MprCase {
        OtherNameInfoLevel = "UNIVERSAL_NAME_INFO_LEVEL でない段",
        PathNotOnDriveCRoot = "ドライブ C の根で始まらない道筋",
        UnreadablePath = "読めない道筋",
    }
}
