//! 答えをゲストの addrinfo と sockaddr の並びにする。

use super::{Address, Entry};
use super::{INET, INET6};

/// ADDRINFOA (32 ビット) の大きさ。
pub(super) const HEADER: u32 = 32;

/// ゲストの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// このブロックの先頭。
    pub at: u32,
    /// 次の答えのブロック (無ければ 0)。
    pub next: u32,
}

/// 答えの SOCKADDR。
pub(super) fn sockaddr(entry: &Entry) -> Vec<u8> {
    let port = entry.port.to_be_bytes();
    match entry.address {
        Address::V4(address) => {
            let mut out = [&[2, 0][..], &port, &address].concat();
            out.resize(16, 0);
            out
        }
        Address::V6 { address, scope } => [&[23, 0][..], &port, &[0; 4], &address, &scope.to_le_bytes()].concat(),
    }
}

/// 答え一つのブロック: ADDRINFOA、SOCKADDR、正しい名前と終わりの 0 の順。長さがブロックの大きさ。
///
/// # Errors
///
/// 番地が 32 ビットを超える置き場所は `None`。
#[must_use]
pub fn encoded(entry: &Entry, place: Place) -> Option<Vec<u8>> {
    let address = sockaddr(entry);
    let length = u32::try_from(address.len()).ok()?;
    let start = place.at.checked_add(HEADER)?;
    let name = match &entry.canonical {
        Some(_) => start.checked_add(length)?,
        None => 0,
    };
    let family = match entry.address {
        Address::V4(_) => INET,
        Address::V6 { .. } => INET6,
    };
    let mut block: Vec<u8> = [entry.flags, family, entry.socktype, entry.protocol, length, name, start, place.next].into_iter().flat_map(u32::to_le_bytes).collect();
    block.extend(address);
    if let Some(canonical) = &entry.canonical {
        block.extend_from_slice(canonical);
        block.push(0);
    }
    Some(block)
}
