//! msacm32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// msacm32 の、扱わない使い方。
    Msacm32Case, Msacm32 {
        CallFlags = "測っていない旗",
        DriversRunOut = "HACMDRIVER の値が尽きた",
        StructSize = "測っていない構造体の大きさ",
        UnknownDriver = "渡していない HACMDRIVERID か HACMDRIVER",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
