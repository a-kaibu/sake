//! AF_INET の番地。

use super::*;

/// `sockaddr_in` の長さ。
pub(super) const INTERNET_ADDRESS: usize = 16;

/// `sockaddr_in` の家族・番地 (通信の順)・port。16 バイトより短ければ EINVAL。
pub(super) fn internet_fields(address: &[u8]) -> Result<(u32, [u8; 4], u16), Errno> {
    let Some(&[low, high, first, second, a, b, c, d]) = address.first_chunk::<8>() else { return Err(Errno::Invalid) };
    if address.len() < INTERNET_ADDRESS {
        return Err(Errno::Invalid);
    }
    Ok((u32::from(u16::from_le_bytes([low, high])), [a, b, c, d], u16::from_be_bytes([first, second])))
}

/// `bind` の `sockaddr_in`。番地と port。
///
/// # 契約
/// - 拒む: 16 バイトより短ければ EINVAL、AF_INET でも、0 番地の `AF_UNSPEC` でもなければ EAFNOSUPPORT
/// - 後: 番地と port @test(sake-linux-core socket::tests::an_internet_address_reads_back)
pub fn internet_binding(address: &[u8]) -> Result<([u8; 4], u16), Errno> {
    let (family, address, port) = internet_fields(address)?;
    if family != INTERNET && !(family == UNSPECIFIED && address == [0; 4]) {
        return Err(Errno::FamilyNotSupported);
    }
    Ok((address, port))
}

/// `connect` の `sockaddr_in`。番地と port。
///
/// # 契約
/// - 拒む: 16 バイトより短ければ EINVAL、AF_INET でなければ EAFNOSUPPORT
/// - 後: 番地と port @test(sake-linux-core socket::tests::an_internet_address_reads_back)
pub fn internet_peer(address: &[u8]) -> Result<([u8; 4], u16), Errno> {
    let (family, address, port) = internet_fields(address)?;
    if family != INTERNET {
        return Err(Errno::FamilyNotSupported);
    }
    Ok((address, port))
}

/// 伝文の送り先の `sockaddr_in`。`AF_UNSPEC` も受ける。
///
/// # 契約
/// - 拒む: 16 バイトより短ければ EINVAL、AF_INET でも `AF_UNSPEC` でもなければ EAFNOSUPPORT
/// - 後: 番地と port @test(sake-linux-core socket::tests::an_internet_address_reads_back)
pub fn internet_destination(address: &[u8]) -> Result<([u8; 4], u16), Errno> {
    let (family, address, port) = internet_fields(address)?;
    if family != INTERNET && family != UNSPECIFIED {
        return Err(Errno::FamilyNotSupported);
    }
    Ok((address, port))
}

/// `connect` の番地が、相手を外す `AF_UNSPEC` か。
///
/// # 契約
/// - 後: 2 バイトに満たなければ `false` @test(sake-linux-core socket::tests::an_internet_address_reads_back)
#[must_use]
pub const fn unspecified(address: &[u8]) -> bool {
    matches!(address, [0, 0, ..])
}

/// `getsockname` の返す `sockaddr_in`。
///
/// # 契約
/// - 後: [`internet_binding`] で読める 16 バイト @test(sake-linux-core socket::tests::an_internet_address_reads_back)
#[must_use]
pub const fn internet_address((address, port): ([u8; 4], u16)) -> [u8; 16] {
    let [a, b, c, d] = address;
    let [first, second] = port.to_be_bytes();
    [2, 0, first, second, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0]
}
