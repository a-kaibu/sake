//! SIMD の整数の演算の意味: 要素ごとの、値だけで決まる純粋な関数。
//!
//! 要素の値は、符号の有無に従って読んだ整数 (`i128`) として正確に計算し、最後に要素の幅へ切り詰めるか飽和させる。

use crate::bits::{low32, low64, ones, sign_extend, signed128, wide, wide128};
use crate::fp::{Status, integer_reciprocal, integer_root};
use crate::inst::{AddSub, Lane, LaneOp, LaneUnary, LongOp, Saturate, ShiftOp, ZeroTest};

/// レジスタの値 `value` の、`index` 番目の要素。
///
/// # 契約
/// - 後: 下から数えた要素のビット (上は 0) @test(lanes_split_and_join_registers)
///
/// 篩型で絞らない: 値はビットの並びで、位置は 128 を法とする
#[flux_rs::spec(fn(u128, Lane, u32) -> u64)]
#[must_use]
pub const fn get(value: u128, lane: Lane, index: u32) -> u64 {
    low64(value.wrapping_shr(index.wrapping_mul(lane.bits()))) & ones(lane.bits())
}

/// レジスタの値 `value` の、`index` 番目の要素を `element` に替えた値。
///
/// # 契約
/// - 後: 他の要素は元のまま @test(lanes_split_and_join_registers)
///
/// 篩型で絞らない: 値はビットの並びで、位置は 128 を法とする
#[flux_rs::spec(fn(u128, Lane, u32, u64) -> u128)]
#[must_use]
pub const fn put(value: u128, lane: Lane, index: u32, element: u64) -> u128 {
    let (mask, at) = (ones(lane.bits()), index.wrapping_mul(lane.bits()));
    (value & !wide128(mask).wrapping_shl(at)) | wide128(element & mask).wrapping_shl(at)
}

/// 全ての要素が `element` の値。
///
/// # 契約
/// - 後: 128 ビットを `element` の下位で埋めた値 @test(lanes_split_and_join_registers)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Lane, u64) -> u128)]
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
///
/// 篩型で絞らない: 値はビットの並びで、上のビットは読まない
#[flux_rs::spec(fn(bool, Lane, u64) -> i128)]
const fn integer(signed: bool, lane: Lane, bits: u64) -> i128 {
    let value = if signed { signed128(sign_extend(bits, lane.bits())) } else { wide128(bits & ones(lane.bits())) };
    value.cast_signed()
}

/// 整数を要素の幅へ切り詰める。
///
/// # 契約
/// - 後: 下位のビット (上は 0) @test(integer_lanes_match_wide_arithmetic)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Lane, i128) -> u64)]
const fn cut(lane: Lane, value: i128) -> u64 {
    low64(value.cast_unsigned()) & ones(lane.bits())
}

/// 整数を要素の範囲へ飽和させる。
///
/// # 契約
/// - 後: 範囲の中で最も近い値。変わったら QC が積もる @test(integer_lanes_match_wide_arithmetic)
/// - 変える: status
///
/// 篩型で絞らない: 値はどの整数もありうる
#[flux_rs::spec(fn(bool, Lane, i128, &mut Status) -> u64)]
const fn saturate(signed: bool, lane: Lane, value: i128, status: &mut Status) -> u64 {
    let top = wide128(ones(lane.bits())).cast_signed();
    let half = top.wrapping_shr(1);
    let (least, most) = if signed { (!half, half) } else { (0, top) };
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

/// 右へずらす。`round` なら、落ちるビットの最上位を足す。
///
/// # 契約
/// - 後: 負の無限大へ丸めた商か、中央を上へ丸めた商 @test(integer_lanes_match_wide_arithmetic)
///
/// 篩型で絞らない: 値はどの整数もありうる
#[flux_rs::spec(fn(i128, u32, bool) -> i128)]
const fn right(value: i128, amount: u32, round: bool) -> i128 {
    let half = match amount.checked_sub(1) {
        Some(top) if round => 1i128.wrapping_shl(top),
        _ => 0,
    };
    value.wrapping_add(half).wrapping_shr(amount)
}

/// 条件が成り立てば全て 1 の要素。
///
/// # 契約
/// - 後: 成り立てば全て 1 (幅の外も)、でなければ 0 @test(integer_lanes_match_wide_arithmetic)
///
/// 篩型で絞らない: ビットの印で、大きさとしては使わない
#[flux_rs::spec(fn(bool) -> u64)]
#[must_use]
pub const fn mask(holds: bool) -> u64 {
    if holds { u64::MAX } else { 0 }
}

/// 桁上がりの無い積。
///
/// # 契約
/// - 後: 下位 8 ビットどうしの積 (15 ビット) @test(integer_lanes_match_wide_arithmetic)
///
/// 篩型で絞らない: 値はビットの並びで、下位 8 ビットだけを読む
#[flux_rs::spec(fn(u64, u64) -> u64)]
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
/// - 変える: status
///
/// 篩型で絞らない: 値はビットの並びで、量は下位 8 ビットを符号つきで読む
#[flux_rs::spec(fn((bool, bool), bool, Lane, i128, i128, &mut Status) -> u64)]
const fn shift_by((round, saturates): (bool, bool), signed: bool, lane: Lane, value: i128, amount: i128, status: &mut Status) -> u64 {
    let distance = if amount.unsigned_abs() > 100 { 100 } else { low32(low64(amount.unsigned_abs())) };
    if amount < 0 {
        return cut(lane, right(value, distance, round));
    }
    if distance < lane.bits() {
        let moved = value.wrapping_shl(distance);
        return if saturates { saturate(signed, lane, moved, status) } else { cut(lane, moved) };
    }
    match (saturates, value) {
        (false, _) | (_, 0) => 0,
        (true, _) => saturate(signed, lane, if value < 0 { i128::MIN } else { i128::MAX }, status),
    }
}

/// 要素ごとの演算。`old` は書き込み先の元の要素。
///
/// # 契約
/// - 後: 幅 `lane` の結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
/// - 変える: status
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(LaneOp, bool, Lane, (u64, u64, u64), &mut Status) -> u64)]
pub const fn binary(op: LaneOp, signed: bool, lane: Lane, (old, n, m): (u64, u64, u64), status: &mut Status) -> u64 {
    let (a, b) = (integer(signed, lane, n), integer(signed, lane, m));
    let base = integer(signed, lane, old);
    let value = match op {
        LaneOp::Add => a.wrapping_add(b),
        LaneOp::Sub => a.wrapping_sub(b),
        LaneOp::Mul => a.wrapping_mul(b),
        LaneOp::MulAdd => base.wrapping_add(a.wrapping_mul(b)),
        LaneOp::MulSub => base.wrapping_sub(a.wrapping_mul(b)),
        LaneOp::PolyMul => wide128(carryless(n, m)).cast_signed(),
        LaneOp::HalvingAdd { round } => a.wrapping_add(b).wrapping_add(if round { 1 } else { 0 }).wrapping_shr(1),
        LaneOp::HalvingSub => a.wrapping_sub(b).wrapping_shr(1),
        LaneOp::SaturatingAdd => return saturate(signed, lane, a.wrapping_add(b), status),
        LaneOp::SaturatingSub => return saturate(signed, lane, a.wrapping_sub(b), status),
        LaneOp::Greater => return mask(a > b),
        LaneOp::GreaterEqual => return mask(a >= b),
        LaneOp::Equal => return mask(a == b),
        LaneOp::Test => return mask(a & b != 0),
        LaneOp::Shift { round, saturate } => {
            return shift_by((round, saturate), signed, lane, a, integer(true, Lane::B, m), status);
        }
        LaneOp::Max => if a > b { a } else { b },
        LaneOp::Min => if a > b { b } else { a },
        LaneOp::Difference => a.wrapping_sub(b).wrapping_abs(),
        LaneOp::DifferenceAdd => base.wrapping_add(a.wrapping_sub(b).wrapping_abs()),
        LaneOp::DoubleMulHigh { round } => {
            return saturate(signed, lane, right(a.wrapping_mul(b).wrapping_mul(2), lane.bits(), round), status);
        }
    };
    cut(lane, value)
}

/// 幅 `lane` の二つから二倍の幅の要素を作る演算。`old` は書き込み先の元の要素 (二倍の幅)。
///
/// # 契約
/// - 後: 二倍の幅の結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
/// - 変える: status
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(LongOp, bool, Lane, (u64, u64, u64), &mut Status) -> u64)]
pub const fn long(op: LongOp, signed: bool, lane: Lane, (old, n, m): (u64, u64, u64), status: &mut Status) -> u64 {
    let (a, b) = (integer(signed, lane, n), integer(signed, lane, m));
    let result = lane.doubled();
    let base = integer(signed, result, old);
    let value = match op {
        LongOp::AddSub(op) => add_or_sub(op, a, b),
        LongOp::Difference => a.wrapping_sub(b).wrapping_abs(),
        LongOp::DifferenceAdd => base.wrapping_add(a.wrapping_sub(b).wrapping_abs()),
        LongOp::Mul => a.wrapping_mul(b),
        LongOp::MulAccumulate(op) => add_or_sub(op, base, a.wrapping_mul(b)),
        LongOp::PolyMul => wide128(carryless(n, m)).cast_signed(),
        LongOp::DoubleMul => return saturate(signed, result, a.wrapping_mul(b).wrapping_mul(2), status),
        LongOp::DoubleMulAccumulate(op) => {
            // 積の二倍と和が、それぞれ飽和する。
            let product = saturate(signed, result, a.wrapping_mul(b).wrapping_mul(2), status);
            return saturate(signed, result, add_or_sub(op, base, integer(signed, result, product)), status);
        }
    };
    cut(result, value)
}

/// 和か差。
///
/// # 契約
/// - 後: `a + b` か `a - b` (2^128 で回る)
///
/// 篩型で絞らない: 値はどの整数もありうる
#[flux_rs::spec(fn(AddSub, i128, i128) -> i128)]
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
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(AddSub, bool, Lane, u64, u64) -> u64)]
#[must_use]
pub const fn widened(op: AddSub, signed: bool, lane: Lane, n: u64, m: u64) -> u64 {
    let result = lane.doubled();
    cut(result, add_or_sub(op, integer(signed, result, n), integer(signed, lane, m)))
}

/// 二倍の幅の和か差の、上半分。
///
/// # 契約
/// - 後: 幅 `lane` の結果 (`round` なら、落ちるビットの最上位を足してから取る) @test(integer_lanes_match_wide_arithmetic)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(AddSub, bool, Lane, u64, u64) -> u64)]
#[must_use]
pub const fn high_half(op: AddSub, round: bool, lane: Lane, n: u64, m: u64) -> u64 {
    let source = lane.doubled();
    cut(lane, right(add_or_sub(op, integer(false, source, n), integer(false, source, m)), lane.bits(), round))
}

/// 二倍の幅の `n` を右へずらして、幅 `lane` にする。
///
/// # 契約
/// - 後: 下位を取るか、飽和した結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
/// - 変える: status
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Option<Saturate>, bool, u32, Lane, u64, &mut Status) -> u64)]
pub const fn narrow(kind: Option<Saturate>, round: bool, amount: u32, lane: Lane, n: u64, status: &mut Status) -> u64 {
    let source = lane.doubled();
    match kind {
        None => cut(lane, right(integer(false, source, n), amount, round)),
        Some(Saturate { from_signed, to_signed }) => {
            saturate(to_signed, lane, right(integer(from_signed, source, n), amount, round), status)
        }
    }
}

/// 幅 `lane` の `n` を広げて左へずらす。
///
/// # 契約
/// - 後: 二倍の幅の結果 @test(integer_lanes_match_wide_arithmetic)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(bool, u32, Lane, u64) -> u64)]
#[must_use]
pub const fn widen(signed: bool, amount: u32, lane: Lane, n: u64) -> u64 {
    cut(lane.doubled(), integer(signed, lane, n).wrapping_shl(amount))
}

/// 即値だけずらす演算。`old` は書き込み先の元の要素。
///
/// # 契約
/// - 後: 幅 `lane` の結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
/// - 変える: status
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(ShiftOp, u32, Lane, u64, u64, &mut Status) -> u64)]
pub const fn shift(op: ShiftOp, amount: u32, lane: Lane, old: u64, n: u64, status: &mut Status) -> u64 {
    let plain = integer(false, lane, n);
    match op {
        ShiftOp::Right { signed, round, accumulate } => {
            let moved = right(integer(signed, lane, n), amount, round);
            cut(lane, if accumulate { moved.wrapping_add(integer(false, lane, old)) } else { moved })
        }
        ShiftOp::RightInsert => {
            let written = ones(lane.bits().wrapping_sub(amount));
            cut(lane, right(plain, amount, false)) | (old & !written)
        }
        ShiftOp::Left => cut(lane, plain.wrapping_shl(amount)),
        ShiftOp::LeftInsert => cut(lane, plain.wrapping_shl(amount)) | (old & ones(amount)),
        ShiftOp::LeftSaturate(Saturate { from_signed, to_signed }) => {
            saturate(to_signed, lane, integer(from_signed, lane, n).wrapping_shl(amount), status)
        }
    }
}

/// 一つの要素だけで決まる演算。`old` は書き込み先の元の要素。
///
/// # 契約
/// - 後: 幅 `lane` の結果。飽和したら QC が積もる @test(unary_lanes_match_a_bit_by_bit_model)
/// - 変える: status
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(LaneUnary, Lane, u64, u64, &mut Status) -> u64)]
pub const fn unary(op: LaneUnary, lane: Lane, old: u64, n: u64, status: &mut Status) -> u64 {
    let value = integer(true, lane, n);
    // 要素を 64 ビットの一番上へ寄せた値。
    let unused = 64u32.wrapping_sub(lane.bits());
    let raised = n.wrapping_shl(unused);
    match op {
        LaneUnary::LeadingZeros => {
            let count = raised.leading_zeros();
            wide(if count > lane.bits() { lane.bits() } else { count })
        }
        LaneUnary::LeadingSigns => {
            let count = if raised.cast_signed() < 0 { raised.leading_ones() } else { raised.leading_zeros() };
            wide((if count > lane.bits() { lane.bits() } else { count }).wrapping_sub(1))
        }
        LaneUnary::Ones => wide(raised.count_ones()),
        LaneUnary::Not => cut(lane, !value),
        LaneUnary::ReverseBits => raised.reverse_bits(),
        LaneUnary::Abs { saturate: false } => cut(lane, value.wrapping_abs()),
        LaneUnary::Abs { saturate: true } => saturate(true, lane, value.wrapping_abs(), status),
        LaneUnary::Neg { saturate: false } => cut(lane, value.wrapping_neg()),
        LaneUnary::Neg { saturate: true } => saturate(true, lane, value.wrapping_neg(), status),
        LaneUnary::AddMixed { signed } => {
            saturate(signed, lane, integer(signed, lane, old).wrapping_add(integer(!signed, lane, n)), status)
        }
        LaneUnary::Compare(test) => mask(match test {
            ZeroTest::Greater => value > 0,
            ZeroTest::GreaterEqual => value >= 0,
            ZeroTest::Equal => value == 0,
            ZeroTest::LessEqual => value <= 0,
            ZeroTest::Less => value < 0,
        }),
        LaneUnary::Reciprocal => integer_reciprocal(n),
        LaneUnary::ReciprocalRoot => integer_root(n),
    }
}

#[cfg(test)]
mod tests;
