//! mpr の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// mpr の、扱わない使い方。
    MprCase, Mpr {
        OtherNameInfoLevel = "UNIVERSAL_NAME_INFO_LEVEL でない段",
        PathNotOnDriveCRoot = "ドライブ C の根で始まらない道筋",
        UnreadablePath = "読めない道筋",
    }
}
