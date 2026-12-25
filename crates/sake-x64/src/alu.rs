//! 演算の意味: 値とフラグだけで決まる純粋な関数。
//!
//! 32 ビットまでの幅は [`sake_cpu::alu`] の同じ式を通し (式を二つ持たない)、ここには 64 ビットの式だけを書く。
//! 値は全て `u64` で、幅より上のビットは読まず、結果では 0 にする。未定義のフラグの扱いも sake-cpu と同じ。

use sake_cpu::Flags;
use sake_cpu::alu::{self as legacy, low32};
pub use sake_cpu::alu::{Cond, DivideError, Shift, Update, bit_test};

use crate::state::{Width, narrow};

/// # 契約
/// - 後: `condition` なら `bit`、でなければ 0
///
/// 篩型で絞らない: フラグのビットの印で、数としての範囲に意味は無い
#[flux_rs::spec(fn(bool, u32) -> u32)]
const fn when(condition: bool, bit: u32) -> u32 {
    if condition { bit } else { 0 }
}

/// # 契約
/// - 後: 64 ビットの `value` の最上位のビット
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u64) -> bool)]
const fn msb(value: u64) -> bool {
    value >> 63 != 0
}

/// # 契約
/// - 後: 64 ビットの `result` から決まる SF・ZF・PF
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u64) -> u32)]
const fn szp(result: u64) -> u32 {
    when(msb(result), Flags::SF) | when(result == 0, Flags::ZF) | when((result & 0xFF).count_ones() & 1 == 0, Flags::PF)
}

/// # 契約
/// - 後: 32 ビットまでの式の答えを 64 ビットに広げたもの
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn((u32, Update)) -> (u64, Update))]
const fn widened(answer: (u32, Update)) -> (u64, Update) {
    (wide(answer.0), answer.1)
}

/// # 契約
/// - 後: `value` と同じ値
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u32) -> u64)]
const fn wide(value: u32) -> u64 {
    let [b0, b1, b2, b3] = value.to_le_bytes();
    u64::from_le_bytes([b0, b1, b2, b3, 0, 0, 0, 0])
}

/// 下と上の 64 ビットをつないだ値。
///
/// # 契約
/// - 後: 下の 64 ビットが `low`、上が `high`
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u64, u64) -> u128)]
const fn join(low: u64, high: u64) -> u128 {
    let [a, b, c, d, e, f, g, h] = low.to_le_bytes();
    let [i, j, k, l, m, n, o, p] = high.to_le_bytes();
    u128::from_le_bytes([a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p])
}

/// # 契約
/// - 後: 下と上の 64 ビット
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u128) -> Pair)]
pub(crate) const fn split(value: u128) -> Pair {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = value.to_le_bytes();
    Pair { low: u64::from_le_bytes([a, b, c, d, e, f, g, h]), high: u64::from_le_bytes([i, j, k, l, m, n, o, p]) }
}

/// 足し算 (ADD・ADC)。
///
/// # 契約
/// - 後: 幅に収めた `a + b + carry` と、六つの状態のフラグ @kani(additions_and_subtractions_are_exact) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64, u64, bool) -> (u64, Update))]
pub const fn add(width: Width, a: u64, b: u64, carry: bool) -> (u64, Update) {
    if let Some(width) = narrow(width) {
        return widened(legacy::add(width, low32(a), low32(b), carry));
    }
    let (sum, first) = a.overflowing_add(b);
    let (result, second) = sum.overflowing_add(if carry { 1 } else { 0 });
    let value = szp(result)
        | when(first || second, Flags::CF)
        | when((a ^ b ^ result) & 0x10 != 0, Flags::AF)
        | when(msb((a ^ result) & (b ^ result)), Flags::OF);
    (result, Update::new(Flags::STATUS, value, 0))
}

/// 引き算 (SUB・SBB・CMP)。
///
/// # 契約
/// - 後: 幅に収めた `a - b - borrow` と、六つの状態のフラグ @kani(additions_and_subtractions_are_exact) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64, u64, bool) -> (u64, Update))]
pub const fn sub(width: Width, a: u64, b: u64, borrow: bool) -> (u64, Update) {
    if let Some(width) = narrow(width) {
        return widened(legacy::sub(width, low32(a), low32(b), borrow));
    }
    let (difference, first) = a.overflowing_sub(b);
    let (result, second) = difference.overflowing_sub(if borrow { 1 } else { 0 });
    let value = szp(result)
        | when(first || second, Flags::CF)
        | when((a ^ b ^ result) & 0x10 != 0, Flags::AF)
        | when(msb((a ^ b) & (a ^ result)), Flags::OF);
    (result, Update::new(Flags::STATUS, value, 0))
}

/// 論理演算 (AND・OR・XOR・TEST) の結果 `result` のフラグ。
///
/// # 契約
/// - 後: 幅に収めた `result` と、CF・OF が 0、AF が未定義のフラグ @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64) -> (u64, Update))]
pub const fn logic(width: Width, result: u64) -> (u64, Update) {
    if let Some(width) = narrow(width) {
        return widened(legacy::logic(width, low32(result)));
    }
    (result, Update::new(Flags::STATUS, szp(result), Flags::AF))
}

/// 1 を足す (INC)。CF は変えない。
///
/// # 契約
/// - 後: 幅に収めた `a + 1` と、CF を除く状態のフラグ @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64) -> (u64, Update))]
pub const fn inc(width: Width, a: u64) -> (u64, Update) {
    let (result, update) = add(width, a, 1, false);
    (result, update.within(!Flags::CF))
}

/// 1 を引く (DEC)。CF は変えない。
///
/// # 契約
/// - 後: 幅に収めた `a - 1` と、CF を除く状態のフラグ @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64) -> (u64, Update))]
pub const fn dec(width: Width, a: u64) -> (u64, Update) {
    let (result, update) = sub(width, a, 1, false);
    (result, update.within(!Flags::CF))
}

/// シフトと回転。回数は幅が 64 なら下の 6 ビット、他は下の 5 ビット。
///
/// # 契約
/// - 後: 幅に収めた結果とフラグ。切り詰めた回数が 0 ならフラグは変えない @kani(shifts_never_panic) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並びで、回数は剰余で取る
#[must_use]
#[flux_rs::spec(fn(Shift, Width, u64, u32, Flags) -> (u64, Update))]
pub const fn shift(op: Shift, width: Width, a: u64, count: u32, flags: Flags) -> (u64, Update) {
    if let Some(width) = narrow(width) {
        return widened(legacy::shift(op, width, low32(a), count, flags));
    }
    let count = count % 64;
    if count == 0 {
        return (a, Update::NONE);
    }
    // OF は回数が 1 のときだけ定義される。AF はシフトでは定義されず、回転は CF と OF だけを書く。
    let overflow_undefined = when(count != 1, Flags::OF);
    let (left, last) = (64u32.wrapping_sub(count), count.wrapping_sub(1));
    let (result, carry, overflow, rotates) = match op {
        Shift::Shl => {
            let (result, carry) = (a.wrapping_shl(count), a.wrapping_shr(left) & 1 != 0);
            (result, carry, msb(result) != carry, false)
        }
        Shift::Shr => (a.wrapping_shr(count), a.wrapping_shr(last) & 1 != 0, msb(a), false),
        Shift::Sar => (a.cast_signed().wrapping_shr(count).cast_unsigned(), a.cast_signed().wrapping_shr(last) & 1 != 0, false, false),
        Shift::Rol => {
            let result = a.rotate_left(count);
            let carry = result & 1 != 0;
            (result, carry, msb(result) != carry, true)
        }
        Shift::Ror => {
            let result = a.rotate_right(count);
            (result, msb(result), msb(result) != msb(result << 1), true)
        }
        Shift::Rcl | Shift::Rcr => {
            // キャリーを最上位に足した 65 ビットの回転。左へ count は右へ 65 - count と同じ。
            let right = match op {
                Shift::Rcl => 65u32.wrapping_sub(count),
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => count,
            };
            let ring = join(a, if flags.any(Flags::CF) { 1 } else { 0 });
            let rotated = split(ring.wrapping_shr(right) | ring.wrapping_shl(65u32.wrapping_sub(right)));
            let (result, carry) = (rotated.low, rotated.high & 1 != 0);
            let overflow = match op {
                Shift::Rcl => msb(result) != carry,
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => msb(result) != msb(result << 1),
            };
            (result, carry, overflow, true)
        }
    };
    let written = when(carry, Flags::CF) | when(overflow, Flags::OF);
    if rotates {
        (result, Update::new(Flags::CF | Flags::OF, written, overflow_undefined))
    } else {
        (result, Update::new(Flags::STATUS, szp(result) | written, Flags::AF | overflow_undefined))
    }
}

/// 二つのレジスタにまたがるシフト (`left` なら SHLD、でなければ SHRD)。空いた所へ `b` が入る。
///
/// # 契約
/// - 後: 幅に収めた結果とフラグ。切り詰めた回数が 0 ならフラグは変えない @kani(shifts_never_panic) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並びで、回数は剰余で取る
#[must_use]
#[flux_rs::spec(fn(bool, Width, u64, u64, u32) -> (u64, Update))]
pub const fn double_shift(left: bool, width: Width, a: u64, b: u64, count: u32) -> (u64, Update) {
    if let Some(width) = narrow(width) {
        return widened(legacy::double_shift(left, width, low32(a), low32(b), count));
    }
    let count = count % 64;
    if count == 0 {
        return (a, Update::NONE);
    }
    let (result, carry) = if left {
        (split(join(b, a).wrapping_shl(count)).high, a.wrapping_shr(64u32.wrapping_sub(count)) & 1 != 0)
    } else {
        (split(join(a, b).wrapping_shr(count)).low, a.wrapping_shr(count.wrapping_sub(1)) & 1 != 0)
    };
    let value = szp(result) | when(carry, Flags::CF) | when(msb(a ^ result), Flags::OF);
    (result, Update::new(Flags::STATUS, value, Flags::AF | when(count != 1, Flags::OF)))
}

/// 幅の 2 倍の値を、幅ごとに分けた組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 下の半分 (割り算では商)。
    pub low: u64,
    /// 上の半分 (割り算では余り)。
    pub high: u64,
}

/// # 契約
/// - 後: 32 ビットまでの組を 64 ビットに広げたもの
const fn widened_pair(pair: legacy::Pair) -> Pair {
    Pair { low: wide(pair.low), high: wide(pair.high) }
}

/// 掛け算が書くフラグ: CF と OF が `overflow`、他は未定義。
///
/// # 契約
/// - 後: CF と OF が `overflow`、SF・ZF・AF・PF が未定義の更新
const fn multiplied(overflow: bool) -> Update {
    Update::new(Flags::STATUS, when(overflow, Flags::CF | Flags::OF), Flags::SF | Flags::ZF | Flags::AF | Flags::PF)
}

/// 符号なしの掛け算 (MUL)。
///
/// # 契約
/// - 後: 幅の 2 倍の積と、上の半分が 0 でなければ立つ CF・OF @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64, u64) -> (Pair, Update))]
pub const fn mul(width: Width, a: u64, b: u64) -> (Pair, Update) {
    if let Some(width) = narrow(width) {
        let (pair, update) = legacy::mul(width, low32(a), low32(b));
        return (widened_pair(pair), update);
    }
    let pair = split(join(a, 0).wrapping_mul(join(b, 0)));
    (pair, multiplied(pair.high != 0))
}

/// 符号つきの掛け算 (IMUL)。
///
/// # 契約
/// - 後: 幅の 2 倍の符号つきの積と、積が幅に収まらなければ立つ CF・OF @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64, u64) -> (Pair, Update))]
pub const fn imul(width: Width, a: u64, b: u64) -> (Pair, Update) {
    if let Some(width) = narrow(width) {
        let (pair, update) = legacy::imul(width, low32(a), low32(b));
        return (widened_pair(pair), update);
    }
    let pair = split(join(a, sign_fill(a)).wrapping_mul(join(b, sign_fill(b))));
    (pair, multiplied(pair.high != sign_fill(pair.low)))
}

/// 64 ビットの値を符号拡張したときの上の 64 ビット。
///
/// # 契約
/// - 後: 最上位のビットが 1 なら全て 1、でなければ 0
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u64) -> u64)]
const fn sign_fill(value: u64) -> u64 {
    if msb(value) { u64::MAX } else { 0 }
}

/// 符号なしの割り算 (DIV)。被除数は `high:low`。
///
/// # 契約
/// - 拒む: 除数が 0 なら `ByZero`、商が幅に収まらなければ `Overflow` @test(divisions_refuse_quotients_that_do_not_fit)
/// - 後: 商 (`low`) と余り (`high`) と、六つの状態のフラグが未定義の更新 @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(Width, u64, u64, u64) -> Result<(Pair, Update), DivideError>)]
pub const fn div(width: Width, low: u64, high: u64, divisor: u64) -> Result<(Pair, Update), DivideError> {
    if let Some(width) = narrow(width) {
        return match legacy::div(width, low32(low), low32(high), low32(divisor)) {
            Ok((pair, update)) => Ok((widened_pair(pair), update)),
            Err(error) => Err(error),
        };
    }
    let (dividend, divisor) = (join(low, high), join(divisor, 0));
    let (Some(quotient), Some(remainder)) = (dividend.checked_div(divisor), dividend.checked_rem(divisor)) else {
        return Err(DivideError::ByZero);
    };
    let quotient = split(quotient);
    if quotient.high != 0 {
        return Err(DivideError::Overflow);
    }
    Ok((Pair { low: quotient.low, high: split(remainder).low }, Update::new(Flags::STATUS, 0, Flags::STATUS)))
}

/// 符号つきの割り算 (IDIV)。被除数は `high:low`。商は 0 の向きへ切り捨て、余りの符号は被除数と同じ。
///
/// # 契約
/// - 拒む: 除数が 0 なら `ByZero`、商が幅に収まらなければ `Overflow` @test(divisions_refuse_quotients_that_do_not_fit)
/// - 後: 商 (`low`) と余り (`high`) と、六つの状態のフラグが未定義の更新 @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(Width, u64, u64, u64) -> Result<(Pair, Update), DivideError>)]
pub const fn idiv(width: Width, low: u64, high: u64, divisor: u64) -> Result<(Pair, Update), DivideError> {
    if let Some(width) = narrow(width) {
        return match legacy::idiv(width, low32(low), low32(high), low32(divisor)) {
            Ok((pair, update)) => Ok((widened_pair(pair), update)),
            Err(error) => Err(error),
        };
    }
    if divisor == 0 {
        return Err(DivideError::ByZero);
    }
    let (dividend, divisor) = (join(low, high).cast_signed(), join(divisor, sign_fill(divisor)).cast_signed());
    // 128 ビットの最小の数を -1 で割った商は 128 ビットにも収まらない。
    let (Some(quotient), Some(remainder)) = (dividend.checked_div(divisor), dividend.checked_rem(divisor)) else {
        return Err(DivideError::Overflow);
    };
    let quotient = split(quotient.cast_unsigned());
    if quotient.high != sign_fill(quotient.low) {
        return Err(DivideError::Overflow);
    }
    Ok((Pair { low: quotient.low, high: split(remainder.cast_unsigned()).low }, Update::new(Flags::STATUS, 0, Flags::STATUS)))
}

/// 立っているビットを探す (BSF、`reverse` なら BSR)。
///
/// # 契約
/// - 後: 幅の値が 0 なら `None` と立った ZF、でなければ見つけたビットの番号と落ちた ZF。他の状態のフラグは未定義 @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並びで、番号は読むだけ
#[must_use]
#[flux_rs::spec(fn(bool, Width, u64) -> (Option<u64>, Update))]
pub const fn bit_scan(reverse: bool, width: Width, a: u64) -> (Option<u64>, Update) {
    let a = a & width.mask();
    let found = if a == 0 {
        None
    } else if reverse {
        Some(wide(63u32.wrapping_sub(a.leading_zeros())))
    } else {
        Some(wide(a.trailing_zeros()))
    };
    (found, Update::new(Flags::STATUS, when(a == 0, Flags::ZF), Flags::STATUS & !Flags::ZF))
}

/// 立っているビットを数える (POPCNT)。
///
/// # 契約
/// - 後: 幅の値の 1 の数と、値が 0 なら立つ ZF (他の状態のフラグは 0) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[must_use]
#[flux_rs::spec(fn(Width, u64) -> (u64, Update))]
pub const fn population(width: Width, a: u64) -> (u64, Update) {
    let a = a & width.mask();
    (wide(a.count_ones()), Update::new(Flags::STATUS, when(a == 0, Flags::ZF), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divisions_refuse_quotients_that_do_not_fit() {
        const MIN: u64 = 1 << 63;
        assert_eq!(div(Width::W64, 1, 0, 0), Err(DivideError::ByZero));
        assert_eq!(div(Width::W64, 0, 1, 1), Err(DivideError::Overflow));
        assert_eq!(div(Width::W64, u64::MAX, 6, 7).unwrap().0, Pair { low: u64::MAX, high: 6 });
        assert_eq!(div(Width::W8, 0, 1, 1), Err(DivideError::Overflow));
        assert_eq!(idiv(Width::W64, 1, 0, 0), Err(DivideError::ByZero));
        // -2^63 は収まり、2^63 と、128 ビットの最小の数を -1 で割った商は収まらない。
        assert_eq!(idiv(Width::W64, MIN, u64::MAX, 1).unwrap().0, Pair { low: MIN, high: 0 });
        assert_eq!(idiv(Width::W64, MIN, 0, 1), Err(DivideError::Overflow));
        assert_eq!(idiv(Width::W64, 0, MIN, u64::MAX), Err(DivideError::Overflow));
        // 余りの符号は被除数と同じ (-7 / 2 = -3 余り -1)。
        assert_eq!(idiv(Width::W64, 7u64.wrapping_neg(), u64::MAX, 2).unwrap().0, Pair { low: 3u64.wrapping_neg(), high: u64::MAX });
    }
}
