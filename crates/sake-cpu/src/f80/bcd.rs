//! 18 桁の詰めた 10 進数 (FBLD・FBSTP) との変換。
//!
//! 10 バイトのうち先頭の 9 バイトが 18 桁 (各バイトの下位 4 ビットが偶数の桁、上位 4 ビットが奇数の桁、
//! 小さい桁から)、最後のバイトのビット 7 が符号 (他のビットは読まない)。照らし合わせる相手は実機の x87
//! (checks/x86-oracle)。

use super::{Exceptions, F80, Integer, Rounding};

/// 詰めた 10 進数の不定値 (FBSTP の無効な演算の結果)。
pub const BCD_INDEFINITE: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0xC0, 0xFF, 0xFF];
/// 18 桁で表せる最大の値。
const LARGEST: u64 = 999_999_999_999_999_999;

impl F80 {
    /// FBLD: 詰めた 10 進数から (誤差なし)。
    ///
    /// # 契約
    /// - 後: 4 ビットごとの値 (10 から 15 の「桁」もその値のまま) を 10 の冪で足した整数に、最後のバイトのビット 7 の符号をつけた値 (0 は符号つきの 0)。例外は起きない @test(bcd_round_trips_and_follows_the_measured_rules) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: BCD からの変換は桁ごとの算術で、値の関係は篩型に載らない
    #[flux_rs::spec(fn([u8; 10]) -> F80)]
    pub fn from_bcd(bytes: [u8; 10]) -> F80 {
        let [d0, d1, d2, d3, d4, d5, d6, d7, d8, sign] = bytes;
        let mut value = 0u64;
        for byte in [d8, d7, d6, d5, d4, d3, d2, d1, d0] {
            // 「桁」は 15 まで、18 桁で 1.7 × 10^18 未満なので u64 に収まる。
            value = value.wrapping_mul(100).wrapping_add(crate::u8_to_u64(byte / 16) * 10 + crate::u8_to_u64(byte % 16));
        }
        let magnitude = F80::from_i64(i64::try_from(value).unwrap_or(i64::MAX));
        if sign & 0x80 != 0 { magnitude.neg() } else { magnitude }
    }

    /// FBSTP: 方向 `rounding` で整数へ丸めて詰めた 10 進数にする。
    ///
    /// # 契約
    /// - 後: (10 バイト、例外、切り上げたか)。丸めた絶対値が 10^18 - 1 を超えるか、NaN・無限大・受け付けない形なら無効な演算で不定値 (不正確は知らせない)。他は丸めた整数の桁と、値の符号 (0 に丸めた負の値も負) @test(bcd_round_trips_and_follows_the_measured_rules) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: BCD への変換は桁ごとの算術で、値の関係は篩型に載らない
    #[flux_rs::spec(fn(Self, Rounding) -> ([u8; 10], Exceptions, bool))]
    pub fn to_bcd(self, rounding: Rounding) -> ([u8; 10], Exceptions, bool) {
        let (int, exceptions, up) = self.to_int(Integer::I64, rounding);
        let magnitude = int.unsigned_abs();
        if exceptions.contains(Exceptions::INVALID) || magnitude > LARGEST {
            return (BCD_INDEFINITE, Exceptions::INVALID, false);
        }
        let mut out = [0u8; 10];
        let mut rest = magnitude;
        for byte in out.iter_mut().take(9) {
            let pair = rest % 100;
            rest /= 100;
            *byte = u8::try_from(((pair / 10) << 4) | (pair % 10)).unwrap_or(0);
        }
        if let Some(sign) = out.last_mut() {
            *sign = if self.negative() { 0x80 } else { 0 };
        }
        (out, exceptions, up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn bcd_round_trips_and_follows_the_measured_rules() {
        // 実機 (Xeon) で測った値: 10 から 15 の「桁」はその値のまま。
        assert_eq!(F80::from_bcd([0x21, 0x43, 0, 0, 0, 0, 0, 0, 0, 0x7F]), F80 { significand: 0x8708_0000_0000_0000, sign_exponent: 0x400B });
        assert_eq!(F80::from_bcd([0xA0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), F80::from_i64(100));
        assert_eq!(F80::from_bcd([0xFF; 10]), F80 { significand: 0xB909_8406_0D35_5548, sign_exponent: 0xC03B });
        assert_eq!(F80::from_bcd([0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80]), F80::ZERO.neg());
        // 10^18 - 1/16 は最も近い値への丸めで 10^18 になり、無効な演算 (不正確は知らせない)。0 へ向けてなら 18 桁の 9。
        let near = F80 { significand: 0xDE0B_6B3A_763F_FFFF, sign_exponent: 0x403A };
        assert_eq!(near.to_bcd(Rounding::Nearest), (BCD_INDEFINITE, Exceptions::INVALID, false));
        assert_eq!(near.to_bcd(Rounding::Zero), ([0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0], Exceptions::PRECISION, false));
        assert_eq!(F80::INDEFINITE.to_bcd(Rounding::Nearest), (BCD_INDEFINITE, Exceptions::INVALID, false));
        let half = F80 { significand: 1 << 63, sign_exponent: 0x3FFE };
        assert_eq!(half.to_bcd(Rounding::Up), ([1, 0, 0, 0, 0, 0, 0, 0, 0, 0], Exceptions::PRECISION, true));
    }

    proptest! {
        #[test]
        fn bcd_values_round_trip(value in -999_999_999_999_999_999i64..=999_999_999_999_999_999) {
            let (bytes, raised, up) = F80::from_i64(value).to_bcd(Rounding::Nearest);
            prop_assert_eq!((raised, up), (Exceptions::NONE, false));
            prop_assert_eq!(F80::from_bcd(bytes), F80::from_i64(value));
            prop_assert!(bytes.iter().take(9).all(|byte| byte >> 4 < 10 && byte & 15 < 10));
        }
    }
}
