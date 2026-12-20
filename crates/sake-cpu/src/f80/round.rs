//! 丸め: 仮数を目的の精度と方向で丸め、指数の範囲 (15 ビット) で桁あふれ・下位桁あふれを決める。

use super::{Exceptions, F80, INTEGER, Precision, Rounded, Rounding, Wrapped, low};

/// `value >> shift` を `rounding` で丸める (符号 `negative` の値の絶対値)。(結果、不正確か、切り上げたか)。
///
/// # 契約
/// - 後: `value >> shift` を `rounding` の方向 (符号 `negative` の値として) で丸めた値と、外へ出たビットがあったか、絶対値を切り上げたか。`shift` が 0 なら `(value, false, false)`。64 を越える `shift` は全てのビットを外へ出す
///
/// 篩型で絞らない: ずらしと丸めはビット演算で、値は篩型に載らない。64 を越えるずらしも決めているので全ての値を受け付ける
#[flux_rs::spec(fn(u64, u32, Rounding, bool) -> (u64, bool, bool))]
pub(crate) fn shift_round(value: u64, shift: u32, rounding: Rounding, negative: bool) -> (u64, bool, bool) {
    if shift == 0 {
        return (value, false, false);
    }
    let wide = u128::from(value);
    let (kept, rest, half) = if shift > 64 { (0u128, wide, None) } else { (wide >> shift, wide & !(u128::MAX << shift), Some(1u128 << (shift - 1))) };
    if rest == 0 {
        return (low(kept), false, false);
    }
    let up = match rounding {
        Rounding::Nearest => half.is_some_and(|half| rest > half || (rest == half && kept & 1 != 0)),
        Rounding::Down | Rounding::Up => rounding.away(negative),
        Rounding::Zero => false,
    };
    (low(kept).wrapping_add(u64::from(up)), true, up)
}

/// `value >> count` で、外へ出たビットを最下位へ寄せる。
///
/// # 契約
/// - 後: `value >> count` に、外へ出たビットが一つでも 1 なら最下位を 1 にした値。`count` が 64 以上なら `value` が 0 でないかだけ
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない。回数は全ての値を受け付ける
#[flux_rs::spec(fn(u64, u32) -> u64)]
pub(crate) fn jam(value: u64, count: u32) -> u64 {
    match count {
        0 => value,
        1..=63 => (value >> count) | u64::from(value << (64 - count) != 0),
        _ => u64::from(value != 0),
    }
}

/// (value:extra) >> count: 新しい仮数と、その下のビット (外へ出たビットは最下位へ寄せる)。
///
/// # 契約
/// - 後: 128 ビットの `value:extra` を `count` だけ右へずらした上位 64 ビットと、その下の 64 ビット (外へ出たビットが一つでも 1 なら最下位を 1 にする)
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない。回数は全ての値を受け付ける
#[flux_rs::spec(fn(u64, u64, u32) -> (u64, u64))]
pub(super) fn jam_extra(value: u64, extra: u64, count: u32) -> (u64, u64) {
    match count {
        0 => (value, extra),
        1..=63 => (value >> count, (value << (64 - count)) | u64::from(extra != 0)),
        64 => (0, value | u64::from(extra != 0)),
        _ => (0, u64::from(value != 0 || extra != 0)),
    }
}

/// 有限の値 (偏った指数 `exponent`、仮数 `significand` とその下のビット `extra`) を精度と方向で丸めて
/// 詰める (SoftFloat の roundPackToExtF80 と同じ規則、小ささは丸めた後で判定)。
///
/// # 契約
/// - 前: `significand` の最上位 (整数ビット) は、正規化した有限の値なら 1 @caller
/// - 後: 符号 `negative`、偏った指数 `exponent`、仮数 `significand:extra` の有限の値を、精度 `precision` と方向 `rounding` で丸めて詰めた値、起きた例外 (不正確・下位桁あふれ・上位桁あふれ)、絶対値を切り上げたか。小ささは丸めた後で判定する (SoftFloat の roundPackToExtF80 と同じ)
///
/// 篩型で絞らない: 丸めと詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(bool, i32, u64, u64, Precision, Rounding) -> Rounded)]
pub(super) fn round_pack(negative: bool, exponent: i32, significand: u64, extra: u64, precision: Precision, rounding: Rounding) -> Rounded {
    let rounded = pack(negative, exponent, significand, extra, precision, rounding);
    let shifted = |by: i32| {
        let exponent = exponent.saturating_add(by);
        // ずらしてもまだ大きすぎれば方向によらず ∞ (切り上げた)、まだ小さすぎれば 0 (実機で確かめた)。
        if exponent > 0x7FFE {
            return Wrapped { value: F80::infinity(negative), inexact: true, up: true };
        }
        if exponent <= 0 {
            return Wrapped { value: F80::zero(negative), inexact: true, up: false };
        }
        let again = pack(negative, exponent, significand, extra, precision, rounding);
        if again.raised.contains(Exceptions::OVERFLOW) {
            return Wrapped { value: F80::infinity(negative), inexact: true, up: true };
        }
        Wrapped { value: again.value, inexact: again.raised.contains(Exceptions::PRECISION), up: again.up }
    };
    let wrapped = if rounded.raised.contains(Exceptions::OVERFLOW) {
        Some(shifted(-WRAP))
    } else if exponent <= 0 && (significand | extra) != 0 {
        // 小ささは丸めた後で判定する: ずらして丸めた値の指数が、ずらす前の 1 より下なら小さすぎる。
        let again = shifted(WRAP);
        (again.value.class() == super::Class::Zero || i32::from(again.value.exponent()) <= WRAP).then_some(again)
    } else {
        None
    };
    Rounded { wrapped, ..rounded }
}

/// 隠していない上位桁あふれ・下位桁あふれで指数をずらす幅 (Intel SDM の 3 × 2^13)。
const WRAP: i32 = 24576;

/// [`round_pack`] の、ずらした値を求めない丸め。
///
/// # 契約
/// - 前: `significand` の最上位 (整数ビット) は、正規化した有限の値なら 1 @caller
/// - 後: [`round_pack`] と同じ値・例外・切り上げで、ずらした値は `None` @test(a_denormal_tie_rounds_to_even_only_when_nearest)
///
/// 篩型で絞らない: 丸めと詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(bool, i32, u64, u64, Precision, Rounding) -> Rounded)]
fn pack(negative: bool, exponent: i32, significand: u64, extra: u64, precision: Precision, rounding: Rounding) -> Rounded {
    let nearest = rounding == Rounding::Nearest;
    let mut raised = Exceptions::NONE;
    let (mut exponent, mut significand) = (exponent, significand);
    if let Some((increment, mask)) = match precision {
        Precision::Extended => None,
        Precision::Double => Some((0x400u64, 0x7FFu64)),
        Precision::Single => Some((0x80_0000_0000u64, 0xFF_FFFF_FFFFu64)),
    } {
        significand |= u64::from(extra != 0);
        let increment = if nearest { increment } else if rounding.away(negative) { mask } else { 0 };
        if exponent <= 0 {
            let tiny = exponent < 0 || significand.checked_add(increment).is_some();
            significand = jam(significand, u32::try_from(1i32.wrapping_sub(exponent)).unwrap_or(u32::MAX));
            let bits = significand & mask;
            if bits != 0 {
                raised = raised.with(Exceptions::PRECISION);
                if tiny {
                    raised = raised.with(Exceptions::UNDERFLOW);
                }
            }
            let truncated = significand & !mask;
            let mut rounded = significand.wrapping_add(increment);
            let exponent = u16::from(rounded & INTEGER != 0);
            let mut mask = mask;
            if nearest && bits << 1 == mask + 1 {
                mask |= mask + 1;
            }
            rounded &= !mask;
            return Rounded { value: F80::pack(negative, exponent, rounded), raised, up: bits != 0 && rounded > truncated, wrapped: None };
        }
        if exponent > 0x7FFE || (exponent == 0x7FFE && significand.checked_add(increment).is_none()) {
            return overflow(negative, rounding, !mask);
        }
        let bits = significand & mask;
        if bits != 0 {
            raised = raised.with(Exceptions::PRECISION);
        }
        let truncated = significand & !mask;
        let (mut rounded, carried) = significand.overflowing_add(increment);
        if carried {
            exponent += 1;
            rounded = INTEGER;
        }
        let mut mask = mask;
        if nearest && bits << 1 == mask + 1 {
            mask |= mask + 1;
        }
        rounded &= !mask;
        let up = bits != 0 && (carried || rounded > truncated);
        return Rounded { value: F80::pack(negative, u16::try_from(exponent).unwrap_or(0x7FFF), rounded), raised, up, wrapped: None };
    }
    let increments = |extra: u64| if nearest { extra >= INTEGER } else { rounding.away(negative) && extra != 0 };
    if exponent <= 0 {
        let tiny = exponent < 0 || !increments(extra) || significand < u64::MAX;
        let (shifted, rest) = jam_extra(significand, extra, u32::try_from(1i32.wrapping_sub(exponent)).unwrap_or(u32::MAX));
        if rest != 0 {
            raised = raised.with(Exceptions::PRECISION);
            if tiny {
                raised = raised.with(Exceptions::UNDERFLOW);
            }
        }
        let mut result = shifted;
        let mut field = 0u16;
        // 同じ近さで偶数へ戻したなら、絶対値は大きくなっていない (C1 = 0。実機で確かめた)。
        let mut up = increments(rest);
        if up {
            result = result.wrapping_add(1);
            if nearest && rest.trailing_zeros() >= 63 {
                result &= !1;
                up = result != shifted;
            }
            field = u16::from(result & INTEGER != 0);
        }
        return Rounded { value: F80::pack(negative, field, result), raised, up, wrapped: None };
    }
    let mut up = increments(extra);
    if exponent > 0x7FFE || (exponent == 0x7FFE && significand == u64::MAX && up) {
        return overflow(negative, rounding, u64::MAX);
    }
    if extra != 0 {
        raised = raised.with(Exceptions::PRECISION);
    }
    if up {
        let (sum, carried) = significand.overflowing_add(1);
        if carried {
            exponent += 1;
            significand = INTEGER;
        } else if nearest && extra.trailing_zeros() >= 63 {
            up = sum & !1 != significand;
            significand = sum & !1;
        } else {
            significand = sum;
        }
    }
    Rounded { value: F80::pack(negative, u16::try_from(exponent).unwrap_or(0x7FFF), significand), raised, up, wrapped: None }
}

/// 上位桁あふれ: 最も近い値への丸めと、0 から遠ざかる方向の丸めでは無限大、それ以外は精度の
/// 最大の有限の値 (`largest` はその仮数)。
///
/// # 契約
/// - 後: 上位桁あふれと不正確を起こし、最も近い値への丸めか 0 から遠ざかる方向の丸めなら符号 `negative` の無限大 (切り上げた)、それ以外は指数 0x7FFE・仮数 `largest` の最大の有限の値 (切り上げていない)
///
/// 篩型で絞らない: 仮数のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(bool, Rounding, u64) -> Rounded)]
pub(super) fn overflow(negative: bool, rounding: Rounding, largest: u64) -> Rounded {
    let raised = Exceptions::OVERFLOW.with(Exceptions::PRECISION);
    if rounding == Rounding::Nearest || rounding.away(negative) {
        Rounded { value: F80::infinity(negative), raised, up: true, wrapped: None }
    } else {
        Rounded { value: F80::pack(negative, 0x7FFE, largest), raised, up: false, wrapped: None }
    }
}

impl F80 {
    /// 厳密な非正規化数 (指数 0、整数のビットが 0、0 でない) を、隠していない下位桁あふれで書く値にする:
    /// 正規化して指数を 24576 ずらした値 (厳密)。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `self` が非正規化数 (擬似非正規化数と 0 を除く) なら、同じ符号で、仮数を整数のビットまで左へずらし、ずらした分を指数から引いて 24576 を足した値 (不正確・切り上げは無し)。それ以外は `None` @test(x87_unmasked_exceptions_match_the_real_cpu)
    pub(super) fn tiny_wrapped(self) -> Option<Wrapped> {
        if self.sign_exponent & 0x7FFF != 0 || self.significand == 0 || self.significand & INTEGER != 0 {
            return None;
        }
        let zeros = self.significand.leading_zeros();
        let exponent = u16::try_from(u32::try_from(WRAP).unwrap_or(0).saturating_add(1).saturating_sub(zeros)).unwrap_or(0);
        Some(Wrapped { value: F80::pack(self.negative(), exponent, self.significand << (zeros & 63)), inexact: false, up: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64 ビットの精度で非正規化数へ丸めるとき、最も近い値への丸めは同じ近さなら偶数へ戻し (絶対値は大きくならない)、
    /// 他の方向は偶数へ戻さない。
    #[test]
    fn a_denormal_tie_rounds_to_even_only_when_nearest() {
        // 指数 0 から一つずらすと、仮数の最下位の 1 がちょうど半分の余りになる。
        let tie = pack(false, 0, 0x8000_0000_0000_0001, 0, Precision::Extended, Rounding::Nearest);
        assert_eq!(tie.value.significand, 0x4000_0000_0000_0000);
        assert!(!tie.up);
        assert_eq!(tie.raised, Exceptions::PRECISION.with(Exceptions::UNDERFLOW));
        // 奇数の側から同じ近さなら、偶数へ切り上げる。
        let odd = pack(false, 0, 0x8000_0000_0000_0003, 0, Precision::Extended, Rounding::Nearest);
        assert_eq!(odd.value.significand, 0x4000_0000_0000_0002);
        assert!(odd.up);
        // 正の無限大の方向は、半分の余りでも切り上げたまま。
        let up = pack(false, 0, 0x8000_0000_0000_0001, 0, Precision::Extended, Rounding::Up);
        assert_eq!(up.value.significand, 0x4000_0000_0000_0001);
        assert!(up.up);
    }

    /// 小ささは丸めた後で判定する: 指数 0 で丸めると最小の正規化数に届くなら下位桁あふれにしない。指数が 0 より
    /// 下なら、丸めで繰り上がっても小さすぎる。どの精度でも、届かない値は小さすぎる。
    #[test]
    fn tininess_is_decided_after_rounding_at_every_precision() {
        let underflow = |exponent: i32, significand: u64, extra: u64, precision: Precision| {
            let rounded = pack(false, exponent, significand, extra, precision, Rounding::Nearest);
            assert!(rounded.raised.contains(Exceptions::PRECISION), "{exponent} {significand:#x} {extra:#x} {precision:?}");
            rounded.raised.contains(Exceptions::UNDERFLOW)
        };
        for precision in [Precision::Double, Precision::Single] {
            assert!(!underflow(0, u64::MAX, 0, precision), "{precision:?} 繰り上がって最小の正規化数");
            assert!(underflow(-1, u64::MAX, 0, precision), "{precision:?} 指数が 0 より下");
            assert!(underflow(0, 0x8000_0000_0000_0001, 0, precision), "{precision:?} 届かない");
        }
        // 64 ビットの精度では、余りの最上位が 1 (切り上げる) で仮数が全て 1 のときだけ届く。
        assert!(!underflow(0, u64::MAX, INTEGER | 1, Precision::Extended));
        assert!(underflow(-1, u64::MAX, INTEGER | 1, Precision::Extended));
        assert!(underflow(0, u64::MAX - 1, INTEGER | 1, Precision::Extended));
        assert!(underflow(0, u64::MAX, 1, Precision::Extended), "切り上げない余り");
    }
}
