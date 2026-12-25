//! 10 進の補正 (DAA・DAS・AAA・AAS・AAM・AAD)。AX とフラグだけで決まる純粋な関数。

use crate::state::{Flags, Width};

use super::{DivideError, Update, szp, when};

/// 10 進の補正の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bcd {
    /// 詰めた 10 進の足し算の後の AL を直す。
    Daa,
    /// 詰めた 10 進の引き算の後の AL を直す。
    Das,
    /// 一桁の 10 進の足し算の後の AX を直す。
    Aaa,
    /// 一桁の 10 進の引き算の後の AX を直す。
    Aas,
    /// AL を底で割り、商を AH、余りを AL に入れる。
    Aam(u8),
    /// AH × 底 + AL を AL に入れ、AH を 0 にする。
    Aad(u8),
}

/// 下の桁を直すか (桁が 9 を超えるか AF)。
///
/// # 契約
/// - 後: `al` の下の桁が 9 を超えるか AF が立っていれば `true`
///
/// 篩型で絞らない: 桁はビットの切り出しで、戻り値は真偽
#[flux_rs::spec(fn(u32, Flags) -> bool)]
const fn low_digit(al: u32, flags: Flags) -> bool {
    al & 0xF > 9 || flags.any(Flags::AF)
}

/// 10 進の補正 `op` を AX の値 `ax` に行う。
///
/// # 契約
/// - 拒む: AAM の底が 0 なら `ByZero`
/// - 後: 直した AX の値 (16 ビット) と、6 つの状態フラグの変更。DAA・DAS は OF、AAA・AAS は OF・SF・ZF・PF、AAM・AAD は OF・AF・CF が未定義 @kani(decimal_adjustments_stay_in_sixteen_bits) @test(decimal_adjustments_keep_decimal_arithmetic)
///
/// 篩型で絞らない: 上位を捨てて 16 ビットだけを読み、結果はビットの切り詰めなので、値は篩型に載らない
#[flux_rs::spec(fn(Bcd, u32, Flags) -> Result<(u32, Update), DivideError>)]
pub const fn bcd(op: Bcd, ax: u32, flags: Flags) -> Result<(u32, Update), DivideError> {
    let (al, ah) = (ax & 0xFF, (ax >> 8) & 0xFF);
    let low = low_digit(al, flags);
    let (result, value, undefined) = match op {
        Bcd::Daa | Bcd::Das => {
            let high = al > 0x99 || flags.any(Flags::CF);
            let step = (if low { 0x06 } else { 0 }) + (if high { 0x60 } else { 0 });
            // DAS の下の桁の借りは、上の桁を直さなくても CF に残る (AL が 6 より小さいとき)。
            let (adjusted, borrowed) = match op {
                Bcd::Das => (al.wrapping_sub(step) & 0xFF, low && al < 6),
                Bcd::Daa | Bcd::Aaa | Bcd::Aas | Bcd::Aam(_) | Bcd::Aad(_) => (al.wrapping_add(step) & 0xFF, false),
            };
            let value = szp(Width::W8, adjusted) | when(high || borrowed, Flags::CF) | when(low, Flags::AF);
            ((ah << 8) | adjusted, value, Flags::OF)
        }
        Bcd::Aaa | Bcd::Aas => {
            // AL から AH への桁上がりも含めて、AX 全体で足し引きする (286 から後の CPU)。
            let adjusted = match (low, op) {
                (false, _) => ax,
                (true, Bcd::Aas) => ax.wrapping_sub(0x106),
                (true, Bcd::Aaa | Bcd::Daa | Bcd::Das | Bcd::Aam(_) | Bcd::Aad(_)) => ax.wrapping_add(0x106),
            };
            (adjusted & 0xFF0F, when(low, Flags::AF | Flags::CF), Flags::OF | Flags::SF | Flags::ZF | Flags::PF)
        }
        Bcd::Aam(base) => {
            let base = u32::from_le_bytes([base, 0, 0, 0]);
            if base == 0 {
                return Err(DivideError::ByZero);
            }
            let digit = al % base;
            (((al / base) << 8) | digit, szp(Width::W8, digit), Flags::OF | Flags::AF | Flags::CF)
        }
        Bcd::Aad(base) => {
            let joined = al.wrapping_add(ah.wrapping_mul(u32::from_le_bytes([base, 0, 0, 0]))) & 0xFF;
            (joined, szp(Width::W8, joined), Flags::OF | Flags::AF | Flags::CF)
        }
    };
    Ok((result, Update::new(Flags::STATUS, value, undefined)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alu::{add, sub};

    /// 0 から 99 を、詰めた 10 進の 1 バイトで。
    const fn packed(value: u32) -> u32 {
        value / 10 * 16 + value % 10
    }

    /// 2 桁の 10 進の全ての組の足し算と引き算が、補正の後で 10 進の答えと桁上がり・借りになる。
    #[test]
    fn decimal_adjustments_keep_decimal_arithmetic() {
        let clear = Flags::from_bits(0);
        for a in 0..100 {
            for b in 0..100 {
                let (sum, flags) = add(Width::W8, packed(a), packed(b), false);
                let (al, after) = bcd(Bcd::Daa, 0xAB00 | sum, flags.apply(clear)).unwrap();
                assert_eq!((al, after.apply(clear).any(Flags::CF)), (0xAB00 | packed((a + b) % 100), a + b > 99), "{a} + {b}");
                let (difference, flags) = sub(Width::W8, packed(a), packed(b), false);
                let (al, after) = bcd(Bcd::Das, 0xAB00 | difference, flags.apply(clear)).unwrap();
                assert_eq!((al, after.apply(clear).any(Flags::CF)), (0xAB00 | packed((100 + a - b) % 100), a < b), "{a} - {b}");
            }
        }
        // 一桁ずつの形: 桁上がりと借りは AH へ行く。
        for a in 0..10 {
            for b in 0..10 {
                let (sum, flags) = add(Width::W8, a, b, false);
                assert_eq!(bcd(Bcd::Aaa, 0x0500 | sum, flags.apply(clear)).unwrap().0, 0x0500 + ((a + b) / 10) * 0x100 + (a + b) % 10);
                let (difference, flags) = sub(Width::W8, a, b, false);
                assert_eq!(bcd(Bcd::Aas, 0x0500 | difference, flags.apply(clear)).unwrap().0, 0x0500 - u32::from(a < b) * 0x100 + (10 + a - b) % 10);
            }
        }
        for product in 0..100 {
            let (digits, _) = bcd(Bcd::Aam(10), product, clear).unwrap();
            assert_eq!(digits, product / 10 * 0x100 + product % 10);
            assert_eq!(bcd(Bcd::Aad(10), digits, clear).unwrap().0, product);
        }
        assert_eq!(bcd(Bcd::Aam(0), 1, clear), Err(DivideError::ByZero));
    }
}
