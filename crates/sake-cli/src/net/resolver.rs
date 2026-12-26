//! ゲストの名前解決の設定。ゲストから届かない番地の DNS サーバー (このプロセスのループバックや IPv6) は、
//! 代わりの番地 [`STAND_IN`] にして、そこへの通信を本当のサーバーへ運ぶ。

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use sake_files::Endpoint;

/// ゲストに見せる DNS サーバーの代わりの番地。
const STAND_IN: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 3);
/// DNS の port。
const DNS: u16 = 53;

/// 代わりの番地の先にある本当のサーバー。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Alias(Option<IpAddr>);

impl Alias {
    /// ゲストの宛先 `to` に実際につなぐ番地。
    pub(crate) fn outward(self, to: Endpoint) -> SocketAddr {
        let address = Ipv4Addr::from(to.address);
        match self.0 {
            Some(real) if address == STAND_IN && to.port == DNS => SocketAddr::new(real, DNS),
            Some(_) | None => SocketAddr::new(IpAddr::V4(address), to.port),
        }
    }

    /// `from` から届いたものを、ゲストに見せる送り手。ゲストの知らない IPv6 の送り手は `None`。
    pub(crate) fn inward(self, from: SocketAddr) -> Option<Endpoint> {
        if from.port() == DNS && self.0 == Some(from.ip()) {
            return Some(Endpoint { address: STAND_IN.octets(), port: DNS });
        }
        match from {
            SocketAddr::V4(from) => Some(Endpoint { address: from.ip().octets(), port: from.port() }),
            SocketAddr::V6(_) => None,
        }
    }
}

/// このプロセスの `/etc/resolv.conf` の内容 `host` から、ゲストの内容と代わりの番地の先を作る。
///
/// ゲストから届くサーバーの行と他の行はそのまま。届かないサーバーは、最初の一つを代わりの番地にする。
pub(crate) fn resolver(host: &str) -> (String, Alias) {
    let mut guest = String::new();
    let mut alias = Alias::default();
    for line in host.lines() {
        let mut words = line.split_ascii_whitespace();
        if words.next() == Some("nameserver") {
            // (IPv6 の番地には `%` で口の名前が付くことがある)
            let address = words.next().and_then(|word| word.split('%').next()).and_then(|word| word.parse::<IpAddr>().ok());
            match address {
                Some(IpAddr::V4(address)) if !address.is_loopback() => {}
                Some(address) => {
                    if alias.0.is_none() {
                        alias = Alias(Some(address));
                        guest.push_str("nameserver 10.0.2.3\n");
                    }
                    continue;
                }
                None => continue,
            }
        }
        guest.push_str(line);
        guest.push('\n');
    }
    (guest, alias)
}

#[cfg(test)]
mod tests;
