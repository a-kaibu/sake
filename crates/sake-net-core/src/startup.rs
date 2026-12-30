//! WSAStartup の版の決め方 (ws2_32)。Windows 実機 (guest/wsastart.golden) で測った。

use sake_winapi::word::Word;

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 最高の版 (2.2)。
pub const HIGHEST: u16 = 0x0202;
/// WSADATA の説明の文 (szDescription、4 バイト目から)。
const DESCRIPTION: &[u8] = b"WinSock 2.0\0";
/// WSADATA の状態の文 (szSystemStatus、261 バイト目から)。
const STATUS: &[u8] = b"Running\0";
/// WSADATA の szSystemStatus の位置。
const STATUS_AT: u32 = 4 + 257;
/// WSADATA の iMaxSockets の位置 (iMaxUdpDg が続く)。
const LIMITS_AT: u32 = STATUS_AT + 129;

/// 64 ビットの WSADATA の szDescription の位置 (版、最大数、lpVendorInfo の後)。
const WIDE_DESCRIPTION_AT: u32 = 16;
/// 64 ビットの WSADATA の szSystemStatus の位置。
const WIDE_STATUS_AT: u32 = WIDE_DESCRIPTION_AT + 257;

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

impl Negotiated {
    /// 番地 `data` の、幅 `word` の WSADATA へ書くもの (番地と内容)。lpVendorInfo と文字列の後ろは書かない。
    #[must_use]
    pub fn writes(self, data: u32, word: Word) -> [(u32, Vec<u8>); 3] {
        let head = [self.version.to_le_bytes().as_slice(), &HIGHEST.to_le_bytes(), DESCRIPTION].concat();
        let limits = [self.max_sockets.to_le_bytes(), self.max_udp.to_le_bytes()].concat();
        match word {
            Word::Narrow => [(data, head), (data.wrapping_add(STATUS_AT), STATUS.to_vec()), (data.wrapping_add(LIMITS_AT), limits)],
            Word::Wide => {
                let versions = head.iter().take(4).copied().chain(limits).collect();
                let description = head.iter().skip(4).copied().collect();
                [(data, versions), (data.wrapping_add(WIDE_DESCRIPTION_AT), description), (data.wrapping_add(WIDE_STATUS_AT), STATUS.to_vec())]
            }
        }
    }
}
