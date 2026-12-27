//! x86 の CONTEXT の欄の位置と値の計算。

/// ゲストが書ける EFLAGS のビット (Windows の EFLAGS_USER_SANITIZE)。
const USER_FLAGS: u32 = 0x003F_4DD7;
/// 割り込みの許し (いつも立てる)。
const INTERRUPTS: u32 = 0x200;

/// 欄の並びの中の一つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// 並びの先頭の位置。
    pub base: usize,
    /// 先頭からの番号。
    pub index: usize,
}

impl Slot {
    /// 4 バイトずつ並ぶ欄の位置。
    ///
    /// # 契約
    /// - 後: `base + 4 * index` (`usize` の最大で止める) @test(tests::slots_are_dwords)
    #[must_use]
    pub const fn at(self) -> usize {
        self.base.saturating_add(self.index.saturating_mul(4))
    }
}

/// CONTEXT の EFLAGS をゲストが書けるビットに絞り、割り込みの許しを立てた値。
///
/// # 契約
/// - 後: ゲストが書けるビットは `value` のまま、他は割り込みの許しのほかは 0 @test(tests::only_user_flags_come_back)
#[must_use]
pub const fn guest_eflags(value: u32) -> u32 {
    value & USER_FLAGS | INTERRUPTS
}

/// FNSAVE の欄のうち、下位 16 ビットだけを残した値。
///
/// # 契約
/// - 後: 下位 16 ビット @test(tests::the_upper_half_is_dropped)
#[must_use]
pub const fn low_half(value: u32) -> u32 {
    value & 0xFFFF
}

#[cfg(test)]
mod tests;
