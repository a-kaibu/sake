//! ws2_32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// ws2_32 の、扱わない使い方。
    Ws2_32Case, Ws2_32 {
        NullWsaData = "NULL の WSADATA",
        RestartAfterCleanup = "全て WSACleanup した後の WSAStartup",
        UnmeasuredWinsockVersion = "Windows で測っていない版 (0.x・1.1・2.0・2.2・3.3 の他)",
        UnwritableWsaData = "書けない WSADATA",
    }
}
