//! winhttp の関数が止める、扱わない使い方。

sake::cases! {
    /// winhttp の、扱わない使い方。
    WinhttpCase {
        UnwritableConfig = "書けない WINHTTP_CURRENT_USER_IE_PROXY_CONFIG",
    }
}
