//! ゲストから見た値の型。ホストのポインタや実体の中の位置と混ぜない。

use kome::{GuestAddr, GuestRange};
use sake_cpu::integer::{saturating_u32_from_usize, u64_from_usize, usize_from_u32};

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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 数値 `value` のアドレス @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub const fn new(value: u32) -> Va {
        Va(value)
    }

    /// ゲストのアドレスとしての数値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ゲストのアドレスとしての数値 @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// `by` バイト先。アドレス空間の終わりを越えたら先頭へ回る (CPU の計算と同じ)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `by` バイト先 (2^32 で割った余り) @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub const fn wrapping_add(self, by: u32) -> Va {
        Va(self.0.wrapping_add(by))
    }

    /// `by` バイト先。アドレス空間の終わりを越えるなら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: アドレス空間の終わりを越えるなら `None`
    /// - 後: `by` バイト先 @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub const fn checked_add(self, by: u32) -> Option<Va> {
        match self.0.checked_add(by) {
            Some(value) => Some(Va(value)),
            None => None,
        }
    }

    /// kome のアドレス。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 0 拡張した kome のアドレス (`from_kome` で戻る) @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub const fn kome(self) -> GuestAddr {
        // 0 拡張。`u64::from` は const fn で使えない。
        let [a, b, c, d] = self.0.to_le_bytes();
        GuestAddr::new(u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]))
    }

    /// kome のアドレスから作る。32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 同じ数値のアドレス @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub fn from_kome(addr: GuestAddr) -> Option<Va> {
        u32::try_from(addr.get()).ok().map(Va)
    }

    /// ここから `len` バイトの範囲。`len` が 0 なら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `len` が 0 (か範囲が終わりを越える) なら `None`
    /// - 後: ここから `len` バイトの範囲 @test(ranges_start_at_the_address)
    #[must_use]
    pub fn range(self, len: u64) -> Option<GuestRange> {
        GuestRange::new(self.kome(), len)
    }
}

/// `value` を `align` (2 の冪) の倍数へ切り上げる。表現できなければ `None`。
///
/// # 契約
/// - 前: `align` は 2 の冪 @caller
/// - 拒む: 32 ビットで表せなければ `None`
/// - 後: `value` 以上で一番小さい `align` の倍数 @test(alignment_picks_the_nearest_multiple)
#[must_use]
pub const fn align_up(value: u32, align: u32) -> Option<u32> {
    let mask = align.wrapping_sub(1);
    match value.checked_add(mask) {
        Some(sum) => Some(sum & !mask),
        None => None,
    }
}

/// `value` を `align` (2 の冪) の倍数へ切り下げる。
///
/// # 契約
/// - 前: `align` は 2 の冪 @caller
/// - 後: `value` 以下で一番大きい `align` の倍数 @test(alignment_picks_the_nearest_multiple)
#[must_use]
pub const fn align_down(value: u32, align: u32) -> u32 {
    value & !align.wrapping_sub(1)
}

/// `usize` の長さを 64 ビットにする。
///
/// # 契約
/// - 前: なし
/// - 後: 同じ数値の 64 ビットの長さ (sake の動くホストでは `usize` は 64 ビット以下) @test(lengths_convert_without_loss)
#[must_use]
pub fn len64(len: usize) -> u64 {
    u64_from_usize(len)
}

/// `usize` の長さを 32 ビットにする。収まらなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 32 ビットの長さ @test(lengths_convert_without_loss)
#[must_use]
pub fn len32(len: usize) -> Option<u32> {
    u32::try_from(len).ok()
}

/// `usize` の長さを 32 ビットにする。収まらなければ `u32::MAX` に飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: 32 ビットに収まれば同じ数値、収まらなければ `u32::MAX` @test(lengths_convert_without_loss)
#[must_use]
pub fn len32_saturating(len: usize) -> u32 {
    saturating_u32_from_usize(len)
}

/// 32 ビットの長さをホストの `usize` にする。
///
/// # 契約
/// - 前: なし
/// - 後: 同じ数値のホストの `usize` の長さ (sake の動くホストでは `usize` は 32 ビット以上) @test(lengths_convert_without_loss)
#[must_use]
pub fn host_len(len: u32) -> usize {
    usize_from_u32(len)
}
