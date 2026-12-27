//! ブロックの値の幅 (32 と 64 ビット) が持つ演算。

use core::fmt::{Debug, LowerHex};
use core::hash::Hash;
use core::ops::{BitAnd, BitOr, BitXor, Not};

/// ブロックの値の一語。32 ビットの CPU は `u32`、64 ビットの CPU は `u64`。
///
/// 簡約が何度も使う演算だけを持つ。他の演算 (上位の積・割り算・比較) は、どちらの幅も収まる 128 ビットの整数で
/// 一度だけ書く ([`crate::ir::Bin::apply`]・[`crate::ir::Wide::apply`])。
pub trait Word: Copy + Default + Eq + Ord + Hash + Debug + LowerHex + From<u32> + Into<u128> + BitAnd<Output = Self> + BitOr<Output = Self> + BitXor<Output = Self> + Not<Output = Self> {
    /// ビットの数 (32 か 64)。
    const BITS: u32;
    /// 全てのビットが 1 の値。
    const MAX: Self;

    /// 下位 32 ビット。
    ///
    /// # 契約
    /// - 後: 下位 32 ビット @test(word_operations_mean_what_their_wide_forms_compute)
    fn low(self) -> u32;
    /// 0 で広げた 64 ビット。
    ///
    /// # 契約
    /// - 後: 上の桁を 0 にした 64 ビットの値 @test(word_operations_mean_what_their_wide_forms_compute)
    fn long(self) -> u64;
    /// 128 ビットの整数の下位の一語。
    ///
    /// # 契約
    /// - 後: 128 ビットの整数の下位の一語 @test(word_operations_mean_what_their_wide_forms_compute)
    fn truncate(wide: u128) -> Self;
    /// 符号つきの値。
    ///
    /// # 契約
    /// - 後: 符号つきの値 @test(word_operations_mean_what_their_wide_forms_compute)
    fn signed(self) -> i128;
    /// 和 (2 の BITS 乗を法とする)。
    ///
    /// # 契約
    /// - 後: 和 (2 の BITS 乗を法とする) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_add(self, other: Self) -> Self;
    /// 差 (2 の BITS 乗を法とする)。
    ///
    /// # 契約
    /// - 後: 差 (2 の BITS 乗を法とする) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_sub(self, other: Self) -> Self;
    /// 積 (2 の BITS 乗を法とする)。
    ///
    /// # 契約
    /// - 後: 積 (2 の BITS 乗を法とする) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_mul(self, other: Self) -> Self;
    /// 左シフト (量は BITS で割った余り)。
    ///
    /// # 契約
    /// - 後: 左シフト (量は BITS で割った余り) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_shl(self, by: u32) -> Self;
    /// 論理右シフト (量は BITS で割った余り)。
    ///
    /// # 契約
    /// - 後: 論理右シフト (量は BITS で割った余り) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_shr(self, by: u32) -> Self;
    /// 算術右シフト (量は BITS で割った余り)。
    ///
    /// # 契約
    /// - 後: 算術右シフト (量は BITS で割った余り) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_sar(self, by: u32) -> Self;
    /// 上から続く 0 のビットの数 (0 なら BITS)。
    ///
    /// # 契約
    /// - 後: 上から続く 0 のビットの数 (0 なら BITS) @test(word_operations_mean_what_their_wide_forms_compute)
    fn leading_zeros(self) -> u32;
    /// 下から続く 0 のビットの数 (0 なら BITS)。
    ///
    /// # 契約
    /// - 後: 下から続く 0 のビットの数 (0 なら BITS) @test(word_operations_mean_what_their_wide_forms_compute)
    fn trailing_zeros(self) -> u32;
}

impl Word for u32 {
    const BITS: u32 = u32::BITS;
    const MAX: u32 = u32::MAX;

    fn low(self) -> u32 {
        self
    }

    fn long(self) -> u64 {
        u64::from(self)
    }

    fn truncate(wide: u128) -> u32 {
        let [a, b, c, d, ..] = wide.to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    fn signed(self) -> i128 {
        i128::from(self.cast_signed())
    }

    fn wrapping_add(self, other: u32) -> u32 {
        u32::wrapping_add(self, other)
    }

    fn wrapping_sub(self, other: u32) -> u32 {
        u32::wrapping_sub(self, other)
    }

    fn wrapping_mul(self, other: u32) -> u32 {
        u32::wrapping_mul(self, other)
    }

    fn wrapping_shl(self, by: u32) -> u32 {
        u32::wrapping_shl(self, by)
    }

    fn wrapping_shr(self, by: u32) -> u32 {
        u32::wrapping_shr(self, by)
    }

    fn wrapping_sar(self, by: u32) -> u32 {
        self.cast_signed().wrapping_shr(by).cast_unsigned()
    }

    fn leading_zeros(self) -> u32 {
        u32::leading_zeros(self)
    }

    fn trailing_zeros(self) -> u32 {
        u32::trailing_zeros(self)
    }
}

impl Word for u64 {
    const BITS: u32 = u64::BITS;
    const MAX: u64 = u64::MAX;

    fn low(self) -> u32 {
        let [a, b, c, d, ..] = self.to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    fn long(self) -> u64 {
        self
    }

    fn truncate(wide: u128) -> u64 {
        let [a, b, c, d, e, f, g, h, ..] = wide.to_le_bytes();
        u64::from_le_bytes([a, b, c, d, e, f, g, h])
    }

    fn signed(self) -> i128 {
        i128::from(self.cast_signed())
    }

    fn wrapping_add(self, other: u64) -> u64 {
        u64::wrapping_add(self, other)
    }

    fn wrapping_sub(self, other: u64) -> u64 {
        u64::wrapping_sub(self, other)
    }

    fn wrapping_mul(self, other: u64) -> u64 {
        u64::wrapping_mul(self, other)
    }

    fn wrapping_shl(self, by: u32) -> u64 {
        u64::wrapping_shl(self, by)
    }

    fn wrapping_shr(self, by: u32) -> u64 {
        u64::wrapping_shr(self, by)
    }

    fn wrapping_sar(self, by: u32) -> u64 {
        self.cast_signed().wrapping_shr(by).cast_unsigned()
    }

    fn leading_zeros(self) -> u32 {
        u64::leading_zeros(self)
    }

    fn trailing_zeros(self) -> u32 {
        u64::trailing_zeros(self)
    }
}

/// 定数 `k` のずらす量 (一語のビットの数で割った余り)。
pub(crate) fn amount<W: Word>(k: W) -> u32 {
    k.low() & W::BITS.wrapping_sub(1)
}
