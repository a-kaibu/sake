//! WSAStartup の版の決め方 (ws2_32)。Windows 実機 (guest/wsastart.golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 最高の版 (2.2)。
pub const HIGHEST: u16 = 0x0202;
/// 頼んだ版に WSAStartup が書く WSADATA の欄と答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Negotiated {
    /// 使う版 (wVersion)。
    pub version: u16,
    /// ソケットの最大数 (iMaxSockets)。
    pub max_sockets: u16,
    /// UDP の最大の大きさ (iMaxUdpDg)。
    pub max_udp: u16,
    /// 扱える版か (偽なら WSAVERNOTSUPPORTED を返し、始めた数に入れない)。
    pub supported: bool,
}

/// 頼んだ版 `requested` (下位のバイトが主の版、上位が副の版) の WSADATA の欄と答え。
///
/// # 契約
/// - 拒む: Windows で測った 0.0・1.1・2.0・2.2・3.3 の他は `None`
/// - 後: 0.0 は扱えず 2.2 として書く。1.1 は 1.1 とソケットの最大数 0x7FFF・UDP の 0xFFBB。2.0・2.2 は頼んだ版、3.3 は 2.2 で、最大数は 0 (guest/wsastart.golden の start.*) @test(sake::guests wsastart::the_default_host_matches_windows) @kani(startup_versions)
///
/// 篩型で絞らない: 版はどの値でも (表と比べるだけ)
#[must_use]
pub const fn negotiate(requested: u16) -> Option<Negotiated> {
    match requested {
        0x0000 => Some(Negotiated { version: HIGHEST, max_sockets: 0, max_udp: 0, supported: false }),
        0x0101 => Some(Negotiated { version: 0x0101, max_sockets: 0x7FFF, max_udp: 0xFFBB, supported: true }),
        0x0002 | 0x0202 => Some(Negotiated { version: requested, max_sockets: 0, max_udp: 0, supported: true }),
        0x0303 => Some(Negotiated { version: HIGHEST, max_sockets: 0, max_udp: 0, supported: true }),
        _ => None,
    }
}
