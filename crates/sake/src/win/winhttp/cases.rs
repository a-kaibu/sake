//! winhttp の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// winhttp の、扱わない使い方。
    WinhttpCase, Winhttp {
        UnwritableConfig = "書けない WINHTTP_CURRENT_USER_IE_PROXY_CONFIG",
    }
}
