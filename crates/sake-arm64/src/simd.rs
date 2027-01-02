//! SIMD の整数の演算の意味: 要素ごとの、値だけで決まる純粋な関数。
//!
//! 要素の値は、符号の有無に従って読んだ整数 (`i128`) として正確に計算し、最後に要素の幅へ切り詰めるか飽和させる。

mod one;
pub use self::one::{narrow, shift, unary, widen};

use sake_isa::{Operands, Sign, Fraction};
use crate::bits::{low32, low64, ones, sign_extend, signed128, wide, wide128};
use crate::fp::{Status, integer_reciprocal, integer_root};
use crate::inst::{AddSub, Lane, LaneOp, LaneUnary, LongOp, Saturate, ShiftOp, ZeroTest};

/// レジスタの値 `value` の、`index` 番目の要素。
///
/// # 契約
/// - 後: 下から数えた要素のビット (上は 0) @test(lanes_split_and_join_registers)
#[must_use]
pub const fn get(value: u128, lane: Lane, index: u32) -> u64 {
    low64(value.wrapping_shr(index.wrapping_mul(lane.bits()))) & ones(lane.bits())
}

/// レジスタの値 `value` の、`index` 番目の要素を `element` に替えた値。
///
/// # 契約
/// - 後: 他の要素は元のまま @test(lanes_split_and_join_registers)
#[must_use]
pub const fn put(value: u128, lane: Lane, index: u32, element: u64) -> u128 {
    let (mask, at) = (ones(lane.bits()), index.wrapping_mul(lane.bits()));
    (value & !wide128(mask).wrapping_shl(at)) | wide128(element & mask).wrapping_shl(at)
}

/// 全ての要素が `element` の値。
///
/// # 契約
/// - 後: 128 ビットを `element` の下位で埋めた値 @test(lanes_split_and_join_registers)
#[must_use]
pub const fn splat(lane: Lane, element: u64) -> u128 {
    let one = element & ones(lane.bits());
    // 全ての要素の最下位のビットだけが 1 の値を掛ける。
    let unit = match lane {
        Lane::B => 0x0101_0101_0101_0101_0101_0101_0101_0101,
        Lane::H => 0x0001_0001_0001_0001_0001_0001_0001_0001,
        Lane::S => 0x0000_0001_0000_0001_0000_0001_0000_0001,
        Lane::D => 0x0000_0000_0000_0001_0000_0000_0000_0001,
    };
    wide128(one).wrapping_mul(unit)
}

/// 要素のビットを整数として読む。
///
/// # 契約
/// - 後: 幅 `lane` の整数の値 @test(integer_lanes_match_wide_arithmetic)
const fn integer(sign: Sign, lane: Lane, bits: u64) -> i128 {
    let value = if sign.is_signed() { signed128(sign_extend(bits, lane.bits())) } else { wide128(bits & ones(lane.bits())) };
    value.cast_signed()
}

/// 整数を要素の幅へ切り詰める。
///
/// # 契約
/// - 後: 下位のビット (上は 0) @test(integer_lanes_match_wide_arithmetic)
const fn cut(lane: Lane, value: i128) -> u64 {
    low64(value.cast_unsigned()) & ones(lane.bits())
}

/// 整数を要素の範囲へ飽和させる。
///
/// # 契約
/// - 後: 範囲の中で最も近い値。変わったら QC が積もる @test(integer_lanes_match_wide_arithmetic)
#[flux_rs::spec(fn(Sign, Lane, i128, &mut Status) -> u64)]
const fn saturate(sign: Sign, lane: Lane, value: i128, status: &mut Status) -> u64 {
    let top = wide128(ones(lane.bits())).cast_signed();
    let half = top.wrapping_shr(1);
    let (least, most) = if sign.is_signed() { (!half, half) } else { (0, top) };
    let near = if value < least {
        least
    } else if value > most {
        most
    } else {
        return cut(lane, value);
    };
    status.raise(Status::SATURATED);
    cut(lane, near)
}

/// 右へずらす。丸めるなら、落ちるビットの最上位を足す。
///
/// # 契約
/// - 後: 負の無限大へ丸めた商か、中央を上へ丸めた商 @test(integer_lanes_match_wide_arithmetic)
const fn right(value: i128, amount: u32, fraction: Fraction) -> i128 {
    let half = match amount.checked_sub(1) {
        Some(top) if matches!(fraction, Fraction::Rounded) => 1i128.wrapping_shl(top),
        _ => 0,
    };
    value.wrapping_add(half).wrapping_shr(amount)
}

/// 条件が成り立てば全て 1 の要素。
///
/// # 契約
/// - 後: 成り立てば全て 1 (幅の外も)、でなければ 0 @test(integer_lanes_match_wide_arithmetic)
#[must_use]
pub(crate) const fn mask(holds: bool) -> u64 {
    if holds { u64::MAX } else { 0 }
}

/// 桁上がりの無い積。
///
/// # 契約
/// - 後: 下位 8 ビットどうしの積 (15 ビット) @test(integer_lanes_match_wide_arithmetic)
const fn carryless(a: u64, b: u64) -> u64 {
    let (a, mut product, mut bit) = (a & 0xFF, 0, 0);
    while bit < 8 {
        if b.wrapping_shr(bit) & 1 == 1 {
            product ^= a.wrapping_shl(bit);
        }
        bit = bit.wrapping_add(1);
    }
    product
}

/// 符号つきの量 `amount` だけ左へ (負なら右へ) ずらす。
///
/// # 契約
/// - 後: 幅 `lane` の結果。`saturates` で入らなければ端の値で、QC が積もる @test(integer_lanes_match_wide_arithmetic)
#[flux_rs::spec(fn((Fraction, bool), Sign, Lane, i128, i128, &mut Status) -> u64)]
const fn shift_by((fraction, saturates): (Fraction, bool), sign: Sign, lane: Lane, value: i128, amount: i128, status: &mut Status) -> u64 {
    let distance = if amount.unsigned_abs() > 100 { 100 } else { low32(low64(amount.unsigned_abs())) };
    if amount < 0 {
        return cut(lane, right(value, distance, fraction));
    }
    if distance < lane.bits() {
        let moved = value.wrapping_shl(distance);
        return if saturates { saturate(sign, lane, moved, status) } else { cut(lane, moved) };
    }
    match (saturates, value) {
        (false, _) | (_, 0) => 0,
        (true, _) => saturate(sign, lane, if value < 0 { i128::MIN } else { i128::MAX }, status),
    }
}

/// 二つの入力を取る演算の要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources {
    /// 書き込み先の元の要素。
    pub old: u64,
    /// 一つ目の入力。
    pub n: u64,
    /// 二つ目の入力。
    pub m: u64,
}

/// 一つの入力を取る演算の要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    /// 書き込み先の元の要素。
    pub old: u64,
    /// 入力。
    pub n: u64,
}

/// 要素ごとの演算。`old` は書き込み先の元の要素。
///
/// # 契約
/// - 後: 幅 `lane` の結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
#[flux_rs::spec(fn(LaneOp, Sign, Lane, Sources, &mut Status) -> u64)]
pub const fn binary(op: LaneOp, sign: Sign, lane: Lane, Sources { old, n, m }: Sources, status: &mut Status) -> u64 {
    let (a, b) = (integer(sign, lane, n), integer(sign, lane, m));
    let base = integer(sign, lane, old);
    let value = match op {
        LaneOp::Add => a.wrapping_add(b),
        LaneOp::Sub => a.wrapping_sub(b),
        LaneOp::Mul => a.wrapping_mul(b),
        LaneOp::MulAdd => base.wrapping_add(a.wrapping_mul(b)),
        LaneOp::MulSub => base.wrapping_sub(a.wrapping_mul(b)),
        LaneOp::PolyMul => wide128(carryless(n, m)).cast_signed(),
        LaneOp::HalvingAdd { fraction } => a.wrapping_add(b).wrapping_add(if matches!(fraction, Fraction::Rounded) { 1 } else { 0 }).wrapping_shr(1),
        LaneOp::HalvingSub => a.wrapping_sub(b).wrapping_shr(1),
        LaneOp::SaturatingAdd => return saturate(sign, lane, a.wrapping_add(b), status),
        LaneOp::SaturatingSub => return saturate(sign, lane, a.wrapping_sub(b), status),
        LaneOp::Greater => return mask(a > b),
        LaneOp::GreaterEqual => return mask(a >= b),
        LaneOp::Equal => return mask(a == b),
        LaneOp::Test => return mask(a & b != 0),
        LaneOp::Shift { fraction, saturate } => {
            return shift_by((fraction, saturate), sign, lane, a, integer(Sign::Signed, Lane::B, m), status);
        }
        LaneOp::Max => if a > b { a } else { b },
        LaneOp::Min => if a > b { b } else { a },
        LaneOp::Difference => a.wrapping_sub(b).wrapping_abs(),
        LaneOp::DifferenceAdd => base.wrapping_add(a.wrapping_sub(b).wrapping_abs()),
        LaneOp::DoubleMulHigh { fraction } => {
            return saturate(sign, lane, right(a.wrapping_mul(b).wrapping_mul(2), lane.bits(), fraction), status);
        }
    };
    cut(lane, value)
}

/// 幅 `lane` の二つから二倍の幅の要素を作る演算。`old` は書き込み先の元の要素 (二倍の幅)。
///
/// # 契約
/// - 後: 二倍の幅の結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
#[flux_rs::spec(fn(LongOp, Sign, Lane, Sources, &mut Status) -> u64)]
pub const fn long(op: LongOp, sign: Sign, lane: Lane, Sources { old, n, m }: Sources, status: &mut Status) -> u64 {
    let (a, b) = (integer(sign, lane, n), integer(sign, lane, m));
    let result = lane.doubled();
    let base = integer(sign, result, old);
    let value = match op {
        LongOp::AddSub(op) => add_or_sub(op, a, b),
        LongOp::Difference => a.wrapping_sub(b).wrapping_abs(),
        LongOp::DifferenceAdd => base.wrapping_add(a.wrapping_sub(b).wrapping_abs()),
        LongOp::Mul => a.wrapping_mul(b),
        LongOp::MulAccumulate(op) => add_or_sub(op, base, a.wrapping_mul(b)),
        LongOp::PolyMul => wide128(carryless(n, m)).cast_signed(),
        LongOp::DoubleMul => return saturate(sign, result, a.wrapping_mul(b).wrapping_mul(2), status),
        LongOp::DoubleMulAccumulate(op) => {
            // 積の二倍と和が、それぞれ飽和する。
            let product = saturate(sign, result, a.wrapping_mul(b).wrapping_mul(2), status);
            return saturate(sign, result, add_or_sub(op, base, integer(sign, result, product)), status);
        }
    };
    cut(result, value)
}

/// 和か差。
const fn add_or_sub(op: AddSub, a: i128, b: i128) -> i128 {
    match op {
        AddSub::Add => a.wrapping_add(b),
        AddSub::Sub => a.wrapping_sub(b),
    }
}

/// 二倍の幅の `n` に、幅 `lane` の `m` を広げて足すか引く。
///
/// # 契約
/// - 後: 二倍の幅の結果 @test(integer_lanes_match_wide_arithmetic)
#[must_use]
pub const fn widened(op: AddSub, sign: Sign, lane: Lane, Operands { a: n, b: m }: Operands<u64>) -> u64 {
    let result = lane.doubled();
    cut(result, add_or_sub(op, integer(sign, result, n), integer(sign, lane, m)))
}

/// 二倍の幅の和か差の、上半分。
///
/// # 契約
/// - 後: 幅 `lane` の結果 (`fraction` が `Rounded` なら、落ちるビットの最上位を足してから取る) @test(integer_lanes_match_wide_arithmetic)
#[must_use]
pub const fn high_half(op: AddSub, fraction: Fraction, lane: Lane, Operands { a: n, b: m }: Operands<u64>) -> u64 {
    let source = lane.doubled();
    cut(lane, right(add_or_sub(op, integer(Sign::Unsigned, source, n), integer(Sign::Unsigned, source, m)), lane.bits(), fraction))
}

#[cfg(test)]
mod tests;
