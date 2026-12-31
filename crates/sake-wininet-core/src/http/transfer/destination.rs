//! 要求の相手の名前と口と、TLS で包むか。

use sake_net_core::inet::outbound::Checks;
use sake_save::Save;

/// 要求の相手。同じ名前と口と包み方の接続は使い回す。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Destination {
    /// 小文字にした名前か IPv4 の番地の文字列。
    pub host: Vec<u8>,
    /// ポート。
    pub port: u16,
    /// TLS で包む (INTERNET_FLAG_SECURE)。
    pub secure: bool,
    /// TLS の相手に確かめない検査。検査の違う要求は接続を分ける。
    pub ignored: Checks,
}

impl Destination {
    /// 名前を引かずに番地の決まる相手 (IPv4 の番地の文字列と `localhost`)。
    /// `localhost` を指す。
    pub(super) fn local(&self) -> bool {
        self.host.eq_ignore_ascii_case(b"localhost")
    }

    pub(super) fn literal(&self) -> Option<[u8; 4]> {
        if self.local() {
            return Some([127, 0, 0, 1]);
        }
        let text = core::str::from_utf8(&self.host).ok()?;
        let address: core::net::Ipv4Addr = text.parse().ok()?;
        Some(address.octets())
    }
}
