//! macOS のソケットの呼び出しの引数の形: `sockaddr_in` と、`setsockopt`・`getsockopt`・`shutdown` の番号。

/// `struct sockaddr_in` の長さ。
pub const SOCKADDR: usize = 16;
/// `AF_INET`。
const FAMILY: u8 = 2;
/// `SOL_SOCKET`。
const SOCKET_LEVEL: u64 = 0xFFFF;

/// `sockaddr_in` の指す番地と port。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peer {
    /// IPv4 の番地。
    pub address: [u8; 4],
    /// port。0 は決まっていない。
    pub port: u16,
}

/// `setsockopt`・`getsockopt` の設定の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 階層。
    pub level: u64,
    /// 階層の中の名前。
    pub name: u64,
}

/// 扱う設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `SO_REUSEADDR`。
    Reuse,
    /// `SO_ERROR`。
    Error,
    /// `SO_TYPE`。
    Kind,
}

/// 閉じる向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Directions {
    /// 受ける向き。
    pub read: bool,
    /// 送る向き。
    pub write: bool,
}

/// 長さ 16 の `AF_INET` の `sockaddr_in` の指す先。他の長さや家族は `None`。
///
/// # 契約
/// - 後: [`sockaddr`] の書いたものは元に戻る @test(an_address_comes_back)
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> Option<Peer>)]
pub const fn peer(bytes: &[u8]) -> Option<Peer> {
    let [_, FAMILY, high, low, a, b, c, d, _, _, _, _, _, _, _, _] = *bytes else { return None };
    Some(Peer { address: [a, b, c, d], port: u16::from_be_bytes([high, low]) })
}

/// `peer` を指す `sockaddr_in` (`sin_len` は 16、残りは 0)。
///
/// # 契約
/// - 後: [`peer`] が元に戻す @test(an_address_comes_back)
#[must_use]
#[flux_rs::spec(fn(Peer) -> [u8; 16])]
pub const fn sockaddr(peer: Peer) -> [u8; 16] {
    let [high, low] = peer.port.to_be_bytes();
    let [a, b, c, d] = peer.address;
    [16, FAMILY, high, low, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// `asked` の指す設定。扱わないものは `None`。
///
/// # 契約
/// - 後: `SOL_SOCKET` の `SO_REUSEADDR`・`SO_ERROR`・`SO_TYPE` だけ @test(only_three_settings_are_known)
#[must_use]
#[flux_rs::spec(fn(Asked) -> Option<Setting>)]
pub const fn setting(asked: Asked) -> Option<Setting> {
    if asked.level != SOCKET_LEVEL {
        return None;
    }
    match asked.name {
        0x0004 => Some(Setting::Reuse),
        0x1007 => Some(Setting::Error),
        0x1008 => Some(Setting::Kind),
        _ => None,
    }
}

/// `shutdown` の `how` の閉じる向き。`SHUT_RD`・`SHUT_WR`・`SHUT_RDWR` の他は `None` (`EINVAL`)。
///
/// # 契約
/// - 後: 0 から 2 だけ @test(three_ways_close_a_socket)
#[must_use]
#[flux_rs::spec(fn(i32) -> Option<Directions>)]
pub const fn shutdown(how: i32) -> Option<Directions> {
    match how {
        0 => Some(Directions { read: true, write: false }),
        1 => Some(Directions { read: false, write: true }),
        2 => Some(Directions { read: true, write: true }),
        _ => None,
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
