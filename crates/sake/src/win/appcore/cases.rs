//! kernel.appcore の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// kernel.appcore の、扱わない使い方。
    AppcoreCase, Appcore {
        OpenedToken = "NULL と疑似トークン (-4・-5・-6) の他のトークン",
    }
}
