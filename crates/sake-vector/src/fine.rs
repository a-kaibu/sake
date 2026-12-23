//! 曲線を線に分ける計算の、小数点の位置を固定した 128 ビットの整数。二の補数で回る四則だけを持つ。

use core::ops::{Add, Neg, Sub};

#[cfg(kani)]
mod proofs;

/// 固定小数点の整数。小数点の位置は使う側が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Fine(i128);

impl Fine {
    /// 整数 `value`。
    ///
    /// # 契約
    /// - 後: `value` の値の数 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(i32) -> Fine)]
    #[must_use]
    pub fn of(value: i32) -> Fine {
        Fine(i128::from(value))
    }

    /// 32 ビットの整数。
    ///
    /// # 契約
    /// - 後: 同じ値。32 ビットに入らなければ近い方の端 @kani(d2d_fine_narrows)
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(Self) -> i32)]
    #[must_use]
    pub fn narrow(self) -> i32 {
        let [a, b, c, d, ..] = self.0.clamp(i128::from(i32::MIN), i128::from(i32::MAX)).to_le_bytes();
        i32::from_le_bytes([a, b, c, d])
    }

    /// 大きさ。
    ///
    /// # 契約
    /// - 後: 符号を除いた数 @kani(d2d_fine_narrows)
    #[must_use]
    pub const fn size(self) -> Fine {
        Fine(self.0.wrapping_abs())
    }

    /// `times` 倍。
    ///
    /// # 契約
    /// - 後: 掛けた数 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (128 ビットで回る)
    #[flux_rs::spec(fn(Self, i32) -> Fine)]
    #[must_use]
    pub fn times(self, times: i32) -> Fine {
        Fine(self.0.wrapping_mul(i128::from(times)))
    }

    /// 2 の `by` 乗倍。
    ///
    /// # 契約
    /// - 後: 左へずらした数 @kani(d2d_fine_narrows)
    ///
    /// 篩型で絞らない: 数はどの値でも (128 ビットで回る)
    #[flux_rs::spec(fn(Self, u32) -> Fine)]
    #[must_use]
    pub const fn lifted(self, by: u32) -> Fine {
        Fine(self.0.wrapping_shl(by))
    }

    /// 2 の `by` 乗で割って切り下げた数。
    ///
    /// # 契約
    /// - 後: 符号を保って右へずらした数 @kani(d2d_fine_narrows)
    ///
    /// 篩型で絞らない: 数はどの値でも (符号を保つ)
    #[flux_rs::spec(fn(Self, u32) -> Fine)]
    #[must_use]
    pub const fn lowered(self, by: u32) -> Fine {
        Fine(self.0.wrapping_shr(by))
    }

    /// `parts` で割って 0 へ切り捨てた商。
    ///
    /// # 契約
    /// - 後: 商。`parts` が 0 なら 0 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (0 で割れば 0)
    #[flux_rs::spec(fn(Self, i32) -> Fine)]
    #[must_use]
    pub fn split(self, parts: i32) -> Fine {
        Fine(self.0.checked_div(i128::from(parts)).unwrap_or_default())
    }
}

impl Add for Fine {
    type Output = Fine;
    fn add(self, other: Fine) -> Fine {
        Fine(self.0.wrapping_add(other.0))
    }
}

impl Sub for Fine {
    type Output = Fine;
    fn sub(self, other: Fine) -> Fine {
        Fine(self.0.wrapping_sub(other.0))
    }
}

impl Neg for Fine {
    type Output = Fine;
    fn neg(self) -> Fine {
        Fine(self.0.wrapping_neg())
    }
}
