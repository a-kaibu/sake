//! dnsapi の関数が止める、扱わない使い方。

sake::cases! {
    /// dnsapi の、扱わない使い方。
    DnsapiCase {
        LongName = "65536 字以上の名前",
        NonAsciiName = "同じでない、ASCII でない字を持つ名前の比べ方 (Windows は並べ方の重みで比べる)",
        UnknownFormat = "0 から 6 の他の DNS_NAME_FORMAT",
    }
}
