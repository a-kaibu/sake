//! dnsapi の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dnsapi の、扱わない使い方。
    DnsapiCase, Dnsapi {
        LongName = "65536 字以上の名前",
        NonAsciiName = "同じでない、ASCII でない字を持つ名前の比べ方 (Windows は並べ方の重みで比べる)",
        UnknownFormat = "0 から 6 の他の DNS_NAME_FORMAT",
    }
}
