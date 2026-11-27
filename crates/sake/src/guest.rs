//! ゲストから見た値の型。ホストのポインタや実体の中の位置と混ぜない。

use kome::{GuestAddr, GuestRange};

/// ページの大きさ (マッピングの粒度)。
pub const PAGE: u32 = 0x1000;
/// 領域を確保するときの粒度。
pub const GRANULE: u32 = 0x1_0000;

/// 32 ビットのゲストの仮想アドレス。
///
/// ホストのポインタにも、配列の添字にもならない。メモリの内容は [`crate::mem::Memory`] を通して読む。
///
/// ```compile_fail
/// let bytes = [0u8; 4];
/// let _ = bytes[sake::guest::Va::new(0)];
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Va(u32);

impl Va {
    /// 数値から作る。
    #[must_use]
    pub const fn new(value: u32) -> Va {
        Va(value)
    }

    /// ゲストのアドレスとしての数値。
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// `by` バイト先。アドレス空間の終わりを越えたら先頭へ回る (CPU の計算と同じ)。
    #[must_use]
    pub const fn wrapping_add(self, by: u32) -> Va {
        Va(self.0.wrapping_add(by))
    }

    /// `by` バイト先。アドレス空間の終わりを越えるなら `None`。
    #[must_use]
    pub const fn checked_add(self, by: u32) -> Option<Va> {
        match self.0.checked_add(by) {
            Some(value) => Some(Va(value)),
            None => None,
        }
    }

    /// kome のアドレス。
    #[must_use]
    pub const fn kome(self) -> GuestAddr {
        // 0 拡張。`u64::from` は const fn で使えない。
        let [a, b, c, d] = self.0.to_le_bytes();
        GuestAddr::new(u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]))
    }

    /// kome のアドレスから作る。32 ビットに収まらなければ `None`。
    #[must_use]
    pub fn from_kome(addr: GuestAddr) -> Option<Va> {
        u32::try_from(addr.get()).ok().map(Va)
    }

    /// ここから `len` バイトの範囲。`len` が 0 なら `None`。
    #[must_use]
    pub fn range(self, len: u64) -> Option<GuestRange> {
        GuestRange::new(self.kome(), len)
    }
}

/// `value` を `align` (2 の冪) の倍数へ切り上げる。表現できなければ `None`。
#[must_use]
pub const fn align_up(value: u32, align: u32) -> Option<u32> {
    let mask = align.wrapping_sub(1);
    match value.checked_add(mask) {
        Some(sum) => Some(sum & !mask),
        None => None,
    }
}

/// `value` を `align` (2 の冪) の倍数へ切り下げる。
#[must_use]
pub const fn align_down(value: u32, align: u32) -> u32 {
    value & !align.wrapping_sub(1)
}

/// `usize` の長さを 64 ビットにする。
#[must_use]
pub fn len64(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

/// `usize` の長さを 32 ビットにする。収まらなければ `None`。
#[must_use]
pub fn len32(len: usize) -> Option<u32> {
    u32::try_from(len).ok()
}

/// 32 ビットの長さをホストの `usize` にする。
#[must_use]
pub fn host_len(len: u32) -> usize {
    usize::try_from(len).unwrap_or(usize::MAX)
}
