//! 要素の幅が変わる演算、単項の演算、シフト。

use sake_isa::{Sign, Fraction};
use sake_arm64::bits::ones;
use sake_arm64::inst::{AddSub, Lane, LaneUnary, LongOp, Saturate, Shape, ShiftOp, ZeroTest};
use sake_cpu::inst::sse::Shift;
use crate::ir::V128;
use crate::ir::vector::{Packed, VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::{doubled, short, width};
use super::{add_or_sub, side};

impl ArmExec<'_> {
    /// 元の半分の要素を、二倍の幅へ広げる。
    pub(super) fn widened_half(&mut self, sign: Sign, lane: Lane, high: bool, n: V128) -> Option<V128> {
        Some(self.each(VectorUn::Extend(sign, side(high), short(lane)?), n))
    }

    /// 答えの要素が二倍の幅の演算 (`d` は前の値)。
    #[flux_rs::spec(fn(&mut Self, LongOp, Sign, Shape, bool, [V128; 3]) -> Option<V128>)]
    pub(super) fn long(&mut self, op: LongOp, sign: Sign, shape: Shape, high: bool, [d, n, m]: [V128; 3]) -> Option<V128> {
        let to = doubled(shape);
        let add = VectorBin::Add(width(to.lane));
        let product = VectorBin::MulLong(sign, side(high), short(shape.lane)?);
        Some(match op {
            LongOp::AddSub(op) => {
                let (n, m) = (self.widened_half(sign, shape.lane, high, n)?, self.widened_half(sign, shape.lane, high, m)?);
                self.both(add_or_sub(op, to.lane), n, m)
            }
            LongOp::Difference | LongOp::DifferenceAdd => {
                // 差の絶対値は、符号なしの元の幅に収まる。
                let distance = self.distance(sign, shape.lane, n, m);
                let distance = self.widened_half(Sign::Unsigned, shape.lane, high, distance)?;
                if op == LongOp::DifferenceAdd { self.both(add, d, distance) } else { distance }
            }
            LongOp::Mul => self.both(product, n, m),
            LongOp::MulAccumulate(op) => {
                let product = self.both(product, n, m);
                self.both(add_or_sub(op, to.lane), d, product)
            }
            LongOp::DoubleMul | LongOp::DoubleMulAccumulate(_) => {
                let product = self.both(product, n, m);
                let twice = self.both(add, product, product);
                let twice = self.mended(to, twice);
                match op {
                    LongOp::DoubleMulAccumulate(op) => self.clamped(op == AddSub::Add, Sign::Signed, to, d, twice),
                    LongOp::DoubleMul | LongOp::AddSub(_) | LongOp::Difference | LongOp::DifferenceAdd | LongOp::Mul | LongOp::MulAccumulate(_) | LongOp::PolyMul => twice,
                }
            }
            LongOp::PolyMul => {
                let (n, m) = (self.widened_half(Sign::Unsigned, shape.lane, high, n)?, self.widened_half(Sign::Unsigned, shape.lane, high, m)?);
                self.carryless_product(to.lane, shape.lane, n, m)
            }
        })
    }

    /// 要素ごとの単項の演算。
    pub(super) fn lane_unary(&mut self, op: LaneUnary, shape: Shape, [old, n]: [V128; 2]) -> Option<V128> {
        let lane = shape.lane;
        Some(match op {
            LaneUnary::Ones => self.each(VectorUn::CountOnes, n),
            LaneUnary::Not => self.each(VectorUn::Not, n),
            LaneUnary::ReverseBits => {
                // 4 ビットずつ表で逆にし、上下を入れ替える。
                let low_nibbles = self.all(lane, 0xF);
                let table = self.constant(0x0F07_0B03_0D05_0901_0E06_0A02_0C04_0800);
                let low = self.both(VectorBin::And, n, low_nibbles);
                let high = self.moved(Shift::Right, lane, n, 4);
                let (low, high) = (self.both(VectorBin::Swizzle, table, low), self.both(VectorBin::Swizzle, table, high));
                let low = self.moved(Shift::Left, lane, low, 4);
                self.both(VectorBin::Or, low, high)
            }
            LaneUnary::Abs { saturate } | LaneUnary::Neg { saturate } => {
                let op = if matches!(op, LaneUnary::Abs { .. }) { VectorUn::Abs(width(lane)) } else { VectorUn::Neg(width(lane)) };
                let value = self.each(op, n);
                if saturate { self.mended(shape, value) } else { value }
            }
            LaneUnary::Compare(test) => {
                let zero = self.constant(0);
                let (a, b) = match test {
                    ZeroTest::Equal => return Some(self.both(VectorBin::Equal(width(lane)), n, zero)),
                    ZeroTest::Greater | ZeroTest::LessEqual => (n, zero),
                    ZeroTest::Less | ZeroTest::GreaterEqual => (zero, n),
                };
                let over = self.over(Sign::Signed, lane, a, b);
                match test {
                    ZeroTest::GreaterEqual | ZeroTest::LessEqual => self.each(VectorUn::Not, over),
                    ZeroTest::Greater | ZeroTest::Less | ZeroTest::Equal => over,
                }
            }
            LaneUnary::LeadingZeros => self.leading_zeros(lane, n),
            LaneUnary::LeadingSigns => self.leading_signs(lane, n),
            LaneUnary::AddMixed { sign } => self.add_mixed(sign, shape, old, n),
            LaneUnary::Reciprocal => self.integer_reciprocal(n),
            LaneUnary::ReciprocalRoot => self.integer_root(n),
        })
    }

    /// 要素ごとの、即値のシフト。
    #[flux_rs::spec(fn(&mut Self, ShiftOp, u32, Shape, V128, V128) -> V128)]
    pub(super) fn lane_shift(&mut self, op: ShiftOp, amount: u32, shape: Shape, old: V128, n: V128) -> V128 {
        let lane = shape.lane;
        match op {
            ShiftOp::Right { sign, fraction, accumulate } => {
                let value = self.right(sign, lane, n, amount, fraction);
                if accumulate { self.both(VectorBin::Add(width(lane)), old, value) } else { value }
            }
            ShiftOp::RightInsert | ShiftOp::LeftInsert => {
                let (value, written) = if op == ShiftOp::RightInsert {
                    (self.right(Sign::Unsigned, lane, n, amount, Fraction::Cut), ones(lane.bits().wrapping_sub(amount)))
                } else {
                    (self.moved(Shift::Left, lane, n, amount), !ones(amount))
                };
                let written = self.all(lane, written);
                self.packed(Packed::Pick(written, [value, old]))
            }
            ShiftOp::Left => self.moved(Shift::Left, lane, n, amount),
            ShiftOp::LeftSaturate(Saturate { from, to }) => {
                let value = self.moved(Shift::Left, lane, n, amount);
                // 戻して元の値にならなければ溢れた。符号なしへの飽和では、負の値も溢れる。
                let back = self.right(to, lane, value, amount, Fraction::Cut);
                let over = self.differs(lane, back, n);
                if to.is_signed() {
                    self.raise(shape, over);
                    let end = self.end_of(lane, n);
                    return self.packed(Packed::Pick(over, [end, value]));
                }
                let full = self.both(VectorBin::Or, value, over);
                if !from.is_signed() {
                    self.raise(shape, over);
                    return full;
                }
                let negative = self.right(Sign::Signed, lane, n, lane.bits(), Fraction::Cut);
                let over = self.both(VectorBin::Or, over, negative);
                self.raise(shape, over);
                self.both(VectorBin::AndNot, full, negative)
            }
        }
    }

    /// 二倍の幅の要素 `value` を、`shape` の要素に収まる範囲へ飽和させる (幅はまだ縮めない)。
    pub(super) fn within(&mut self, kind: Saturate, shape: Shape, value: V128) -> V128 {
        let (from, bits) = (doubled(shape), shape.lane.bits());
        let top = if kind.to.is_signed() { ones(bits.wrapping_sub(1)) } else { ones(bits) };
        let most = self.all(from.lane, top);
        let mut kept = self.extreme(false, kind.from, from.lane, value, most);
        if kind.from.is_signed() {
            let least = self.all(from.lane, if kind.to.is_signed() { !top } else { 0 });
            kept = self.extreme(true, Sign::Signed, from.lane, kept, least);
        }
        let over = self.differs(from.lane, kept, value);
        self.raise(from, over);
        kept
    }
}
