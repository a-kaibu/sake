//! 要素ごとの整数の命令の持ち上げ。意味は参照実行器 (sake-arm64 の `exec/vector.rs` と `simd`) と同じ。

use sake_arm64::Vreg;
use sake_arm64::inst::{AddSub, Lane, LaneOp, LaneUnary, LongOp, Second, Shape, Vector};
use sake_cpu::inst::sse::Shift;

use crate::ir::V128;
use crate::ir::vector::{Half, VectorBin};

use super::exec::ArmExec;
use super::vector::{doubled, width};

mod lanewise;
mod widen;

/// 持ち上げる命令か。要素ごとに違う量のシフト・多項式の積・先頭のビットの数え上げ・逆数の見積もりは参照実行器が動かす。
///
/// # 契約
/// - 後: [`ArmExec::vector`] が拒まない命令なら真 @test(the_arm64_reach_is_where_the_lifter_ends)
#[must_use]
pub(super) const fn lifted(inst: Vector) -> bool {
    match inst {
        Vector::Lanes { op, .. } | Vector::Pairs { op, .. } | Vector::Across { op, .. } => match op {
            LaneOp::PolyMul | LaneOp::Shift { .. } => false,
            LaneOp::Add
            | LaneOp::Sub
            | LaneOp::Mul
            | LaneOp::MulAdd
            | LaneOp::MulSub
            | LaneOp::HalvingAdd { .. }
            | LaneOp::HalvingSub
            | LaneOp::SaturatingAdd
            | LaneOp::SaturatingSub
            | LaneOp::Greater
            | LaneOp::GreaterEqual
            | LaneOp::Equal
            | LaneOp::Test
            | LaneOp::Max
            | LaneOp::Min
            | LaneOp::Difference
            | LaneOp::DifferenceAdd
            | LaneOp::DoubleMulHigh { .. } => true,
        },
        Vector::Unary { op, .. } => match op {
            LaneUnary::LeadingSigns | LaneUnary::LeadingZeros | LaneUnary::AddMixed { .. } | LaneUnary::Reciprocal | LaneUnary::ReciprocalRoot => false,
            LaneUnary::Ones | LaneUnary::Not | LaneUnary::ReverseBits | LaneUnary::Abs { .. } | LaneUnary::Neg { .. } | LaneUnary::Compare(_) => true,
        },
        Vector::Long { op, .. } => match op {
            LongOp::PolyMul => false,
            LongOp::AddSub(_) | LongOp::Difference | LongOp::DifferenceAdd | LongOp::Mul | LongOp::MulAccumulate(_) | LongOp::DoubleMul | LongOp::DoubleMulAccumulate(_) => true,
        },
        Vector::Logic { .. }
        | Vector::AcrossLong { .. }
        | Vector::PairsLong { .. }
        | Vector::Shift { .. }
        | Vector::Narrow { .. }
        | Vector::NarrowHigh { .. }
        | Vector::Widen { .. }
        | Vector::Wide { .. } => true,
    }
}

/// 足し算か引き算の、要素ごとの演算。
const fn add_or_sub(op: AddSub, lane: Lane) -> VectorBin {
    match op {
        AddSub::Add => VectorBin::Add(width(lane)),
        AddSub::Sub => VectorBin::Sub(width(lane)),
    }
}

/// 元の値の、どちらの半分を使うか。
pub(super) const fn side(high: bool) -> Half {
    if high { Half::High } else { Half::Low }
}

impl ArmExec<'_> {
    /// 要素ごとの整数の命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 ([`lifted`] が偽) なら `None`
    /// - 後: 参照実行器の vector::execute と同じ @test(arm64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn vector(&mut self, inst: Vector) -> Option<()> {
        match inst {
            Vector::Logic { op, shape, rd, rn, rm } => {
                let value = self.vector_logic(op, [rd, rn, rm]);
                self.finish(shape, rd, value);
            }
            Vector::Lanes { op, signed, shape, rd, rn, rm } => {
                let values = [self.v(rd), self.v(rn), self.second(shape.lane, rm)];
                let value = self.lanewise(op, signed, shape, values)?;
                self.finish(shape, rd, value);
            }
            Vector::Pairs { op, signed, shape, rd, rn, rm } => {
                let (old, pair) = (self.v(rd), [self.v(rn), self.v(rm)]);
                let firsts = self.gathered(shape, pair, |at| at.wrapping_mul(2));
                let seconds = self.gathered(shape, pair, |at| at.wrapping_mul(2).wrapping_add(1));
                let value = self.lanewise(op, signed, shape, [old, firsts, seconds])?;
                self.finish(shape, rd, value);
            }
            Vector::Across { op, signed, shape, rd, rn } => {
                let n = self.v(rn);
                let value = self.folded(op, signed, shape, n)?;
                self.finish(Shape { lane: shape.lane, count: 1 }, rd, value);
            }
            Vector::AcrossLong { signed, shape, rd, rn } => {
                let n = self.v(rn);
                let n = self.cut_to(shape, n);
                let pairs = self.pair_sums(signed, shape.lane, n);
                let lane = shape.lane.doubled();
                let value = self.folded(LaneOp::Add, signed, Shape { lane, count: shape.count.wrapping_shr(1) }, pairs)?;
                self.finish(Shape { lane, count: 1 }, rd, value);
            }
            Vector::PairsLong { signed, accumulate, shape, rd, rn } => {
                let (old, n) = (self.v(rd), self.v(rn));
                let to = Shape { lane: shape.lane.doubled(), count: shape.count.wrapping_shr(1) };
                let sums = self.pair_sums(signed, shape.lane, n);
                let value = if accumulate { self.both(VectorBin::Add(width(to.lane)), old, sums) } else { sums };
                self.finish(to, rd, value);
            }
            Vector::Unary { op, shape, rd, rn } => {
                let n = self.v(rn);
                let value = self.lane_unary(op, shape, n)?;
                self.finish(shape, rd, value);
            }
            Vector::Shift { op, amount, shape, rd, rn } => {
                let (old, n) = (self.v(rd), self.v(rn));
                let value = self.lane_shift(op, amount, shape, old, n);
                self.finish(shape, rd, value);
            }
            Vector::Narrow { saturate, round, amount, shape, high, rd, rn } => {
                let n = self.v(rn);
                let from = doubled(shape);
                let signed = saturate.is_some_and(|kind| kind.from_signed);
                let value = self.right(signed, from.lane, n, amount, round);
                let value = match saturate {
                    Some(kind) => self.within(kind, shape, value),
                    None => value,
                };
                let value = self.arranged(shape.lane, [value; 2], |at| at.wrapping_mul(2));
                self.set_narrow(shape, high, rd, value);
            }
            Vector::NarrowHigh { op, round, shape, high, rd, rn, rm } => {
                let (n, m) = (self.v(rn), self.v(rm));
                let lane = shape.lane.doubled();
                let mut value = self.both(add_or_sub(op, lane), n, m);
                if round {
                    let half = self.all(lane, 1u64.wrapping_shl(shape.lane.bits().wrapping_sub(1)));
                    value = self.both(VectorBin::Add(width(lane)), value, half);
                }
                let value = self.arranged(shape.lane, [value; 2], |at| at.wrapping_mul(2).wrapping_add(1));
                self.set_narrow(shape, high, rd, value);
            }
            Vector::Widen { signed, amount, shape, high, rd, rn } => {
                let n = self.v(rn);
                let value = self.widened_half(signed, shape.lane, high, n)?;
                let value = self.moved(Shift::Left, shape.lane.doubled(), value, amount);
                self.finish(doubled(shape), rd, value);
            }
            Vector::Long { op, signed, shape, high, rd, rn, rm } => {
                let values = [self.v(rd), self.v(rn), self.second(shape.lane, rm)];
                let value = self.long(op, signed, shape, high, values)?;
                self.finish(doubled(shape), rd, value);
            }
            Vector::Wide { op, signed, shape, high, rd, rn, rm } => {
                let (n, m) = (self.v(rn), self.v(rm));
                let m = self.widened_half(signed, shape.lane, high, m)?;
                let value = self.both(add_or_sub(op, shape.lane.doubled()), n, m);
                self.finish(doubled(shape), rd, value);
            }
        }
        Some(())
    }

    /// 命令の答えを書く。
    pub(super) fn finish(&mut self, shape: Shape, rd: Vreg, value: V128) {
        let value = self.cut_to(shape, value);
        self.set_v(rd, value);
    }

    /// 幅を半分にした答え (下位の 64 ビット) を書く。`high` なら `rd` の上位へ書いて下位を残す。
    pub(super) fn set_narrow(&mut self, shape: Shape, high: bool, rd: Vreg, value: V128) {
        if high {
            let old = self.v(rd);
            let value = self.arranged(Lane::D, [old, value], |at| at.wrapping_mul(2));
            self.set_v(rd, value);
        } else {
            self.finish(shape, rd, value);
        }
    }

    /// 二つ目の元。
    pub(super) fn second(&mut self, lane: Lane, rm: Second) -> V128 {
        match rm {
            Second::All(rm) => self.v(rm),
            Second::One(rm, index) => {
                let whole = self.v(rm);
                self.repeated(lane, whole, index)
            }
        }
    }
}
