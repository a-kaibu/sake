//! shcore の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shcore の、扱わない使い方。
    ShcoreCase, Shcore {
        OtherDpiType = "MDT_EFFECTIVE_DPI (0) の他の種類の GetDpiForMonitor",
        UnwritableReceiver = "書けない受け取り先",
    }
}
