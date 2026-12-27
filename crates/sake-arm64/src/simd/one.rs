//! 要素を一つだけ読む演算: 幅を変える・ずらす・符号や数を調べる。

use super::*;

/// 二倍の幅の `n` を右へずらして、幅 `lane` にする。
///
/// # 契約
/// - 後: 下位を取るか、飽和した結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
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
#[must_use]
pub const fn widen(signed: bool, amount: u32, lane: Lane, n: u64) -> u64 {
    cut(lane.doubled(), integer(signed, lane, n).wrapping_shl(amount))
}

/// 即値だけずらす演算。`old` は書き込み先の元の要素。
///
/// # 契約
/// - 後: 幅 `lane` の結果。飽和したら QC が積もる @test(integer_lanes_match_wide_arithmetic)
#[flux_rs::spec(fn(ShiftOp, u32, Lane, Changed, &mut Status) -> u64)]
pub const fn shift(op: ShiftOp, amount: u32, lane: Lane, Changed { old, n }: Changed, status: &mut Status) -> u64 {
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
#[flux_rs::spec(fn(LaneUnary, Lane, Changed, &mut Status) -> u64)]
pub const fn unary(op: LaneUnary, lane: Lane, Changed { old, n }: Changed, status: &mut Status) -> u64 {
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
