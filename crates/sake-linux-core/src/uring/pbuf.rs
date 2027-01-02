//! バッファの輪の登録 (`IORING_REGISTER_PBUF_RING`・`UNREGISTER_PBUF_RING`・`PBUF_STATUS`) の引数の確かめ。

use crate::errno::Errno;

/// `IOU_PBUF_RING_MMAP`。
const MMAP: u16 = 1;
/// ページのバイト数。
const PAGE: u64 = 4096;

/// 登録を頼まれた輪 (`struct io_uring_buf_reg`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asking {
    /// 輪のメモリ。
    pub backing: Backing,
    /// 要素の数。
    pub entries: u16,
    /// 組。
    pub group: u16,
}

/// 輪のメモリを持つ側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backing {
    /// プログラムが番地で渡した。
    Given(u64),
    /// カーネルが取り、`mmap` で見せる (`IOU_PBUF_RING_MMAP`)。
    Kernel,
}

/// `struct io_uring_buf_reg` の欄。
struct Fields {
    address: u64,
    entries: u32,
    group: u16,
    flags: u16,
    reserved: bool,
}

/// 40 バイトの並びを読む。
fn fields(bytes: &[u8; 40]) -> Fields {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, ..] = *bytes;
    Fields { address: u64::from_le_bytes([a, b, c, d, e, f, g, h]), entries: u32::from_le_bytes([i, j, k, l]), group: u16::from_le_bytes([m, n]), flags: u16::from_le_bytes([o, p]), reserved: bytes.iter().skip(16).any(|byte| *byte != 0) }
}

/// 登録の引数を確かめる。
///
/// # 契約
/// - 拒む: 予約の欄・知らない旗・揃わない番地・2 の冪でないか 65536 以上の数は EINVAL、番地を渡すなら 0 は EFAULT、
///   `IOU_PBUF_RING_MMAP` で番地を渡せば EINVAL
/// - 後: 頼まれたメモリと数と組 @test(sake-linux-core uring::tests::rings::ring_registrations_are_checked_as_linux_does)
///
/// # Errors
///
/// 上の条件。
pub fn admits_ring(bytes: &[u8; 40]) -> Result<Asking, Errno> {
    let Fields { address, entries, group, flags, reserved } = fields(bytes);
    if reserved || flags & !MMAP != 0 {
        return Err(Errno::Invalid);
    }
    let backing = if flags & MMAP == 0 {
        if address == 0 {
            return Err(Errno::BadAddress);
        }
        if !address.is_multiple_of(PAGE) {
            return Err(Errno::Invalid);
        }
        Backing::Given(address)
    } else if address == 0 {
        Backing::Kernel
    } else {
        return Err(Errno::Invalid);
    };
    match u16::try_from(entries) {
        Ok(entries) if entries.is_power_of_two() => Ok(Asking { backing, entries, group }),
        Ok(_) | Err(_) => Err(Errno::Invalid),
    }
}

/// 登録を解く引数の組。
///
/// # 契約
/// - 拒む: 予約の欄か旗があれば EINVAL
/// - 後: 頼まれた組 @test(sake-linux-core uring::tests::rings::ring_registrations_are_checked_as_linux_does)
///
/// # Errors
///
/// 上の条件。
pub fn asked_group(bytes: &[u8; 40]) -> Result<u16, Errno> {
    let Fields { group, flags, reserved, .. } = fields(bytes);
    if reserved || flags != 0 { Err(Errno::Invalid) } else { Ok(group) }
}

/// 様子を尋ねる引数 (`struct io_uring_buf_status`) の組。
///
/// # 契約
/// - 拒む: 予約の欄があれば EINVAL、16 ビットを超える組は ENOENT
/// - 後: 頼まれた組 @test(sake-linux-core uring::tests::rings::ring_registrations_are_checked_as_linux_does)
///
/// # Errors
///
/// 上の条件。
pub fn asked_status(bytes: &[u8; 40]) -> Result<u16, Errno> {
    let [a, b, c, d, ..] = *bytes;
    if bytes.iter().skip(8).any(|byte| *byte != 0) {
        return Err(Errno::Invalid);
    }
    u16::try_from(u32::from_le_bytes([a, b, c, d])).map_err(|_| Errno::NoEntry)
}
