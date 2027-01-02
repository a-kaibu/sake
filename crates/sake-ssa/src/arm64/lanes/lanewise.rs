//! 要素ごとの 2 オペランドの演算。

use sake_isa::{Sign, Fraction};
use sake_arm64::Vreg;
use sake_arm64::inst::{Lane, LaneOp, Shape, VectorLogic};
use sake_cpu::inst::sse::Shift;
use crate::ir::V128;
use crate::ir::vector::{Half, Packed, Short, VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::{short, small, tiny, width};

impl ArmExec<'_> {
    /// 128 ビットの論理演算の値。
    #[flux_rs::spec(fn(&mut Self, VectorLogic, [Vreg; 3]) -> V128)]
    pub(super) fn vector_logic(&mut self, op: VectorLogic, registers: [Vreg; 3]) -> V128 {
        let [d, n, m] = registers.map(|reg| self.v(reg));
        match op {
            VectorLogic::And => self.both(VectorBin::And, n, m),
            VectorLogic::AndNot => self.both(VectorBin::AndNot, n, m),
            VectorLogic::Or => self.both(VectorBin::Or, n, m),
            VectorLogic::OrNot => {
                let other = self.each(VectorUn::Not, m);
                self.both(VectorBin::Or, n, other)
            }
            VectorLogic::Xor => self.both(VectorBin::Xor, n, m),
            VectorLogic::Select => self.packed(Packed::Pick(d, [n, m])),
            VectorLogic::InsertTrue => self.packed(Packed::Pick(m, [n, d])),
            VectorLogic::InsertFalse => self.packed(Packed::Pick(m, [d, n])),
        }
    }

    /// 要素ごとの二項の演算 (`d` は前の値)。
    #[flux_rs::spec(fn(&mut Self, LaneOp, Sign, Shape, [V128; 3]) -> Option<V128>)]
    pub(super) fn lanewise(&mut self, op: LaneOp, sign: Sign, shape: Shape, [d, n, m]: [V128; 3]) -> Option<V128> {
        let lane = shape.lane;
        let add = VectorBin::Add(width(lane));
        Some(match op {
            LaneOp::Add => self.both(add, n, m),
            LaneOp::Sub => self.both(VectorBin::Sub(width(lane)), n, m),
            LaneOp::Mul => self.product(lane, n, m),
            LaneOp::MulAdd => {
                let product = self.product(lane, n, m);
                self.both(add, d, product)
            }
            LaneOp::MulSub => {
                let product = self.product(lane, n, m);
                self.both(VectorBin::Sub(width(lane)), d, product)
            }
            // a + b = 2 (a & b) + (a ^ b) = 2 (a | b) − (a ^ b)。
            LaneOp::HalvingAdd { fraction } => match tiny(lane) {
                Some(tiny) if fraction == Fraction::Rounded && !sign.is_signed() => self.both(VectorBin::Average(tiny), n, m),
                Some(_) | None => {
                    let apart = self.both(VectorBin::Xor, n, m);
                    let apart = self.right(sign, lane, apart, 1, Fraction::Cut);
                    let shared = self.both(if fraction == Fraction::Rounded { VectorBin::Or } else { VectorBin::And }, n, m);
                    self.both(if fraction == Fraction::Rounded { VectorBin::Sub(width(lane)) } else { add }, shared, apart)
                }
            },
            // a − b = (a ^ b) − 2 (!a & b)。
            LaneOp::HalvingSub => {
                let apart = self.both(VectorBin::Xor, n, m);
                let apart = self.right(sign, lane, apart, 1, Fraction::Cut);
                let borrowed = self.both(VectorBin::AndNot, m, n);
                self.both(VectorBin::Sub(width(lane)), apart, borrowed)
            }
            LaneOp::SaturatingAdd => self.clamped(true, sign, shape, n, m),
            LaneOp::SaturatingSub => self.clamped(false, sign, shape, n, m),
            LaneOp::Greater => self.over(sign, lane, n, m),
            LaneOp::GreaterEqual => {
                let below = self.over(sign, lane, m, n);
                self.each(VectorUn::Not, below)
            }
            LaneOp::Equal => self.both(VectorBin::Equal(width(lane)), n, m),
            LaneOp::Test => {
                let (shared, zero) = (self.both(VectorBin::And, n, m), self.constant(0));
                self.differs(lane, shared, zero)
            }
            LaneOp::Max => self.extreme(true, sign, lane, n, m),
            LaneOp::Min => self.extreme(false, sign, lane, n, m),
            LaneOp::Difference => self.distance(sign, lane, n, m),
            LaneOp::DifferenceAdd => {
                let distance = self.distance(sign, lane, n, m);
                self.both(add, d, distance)
            }
            LaneOp::DoubleMulHigh { fraction } => self.double_high(fraction, shape, n, m)?,
            LaneOp::PolyMul => self.carryless_product(lane, lane, n, m),
            LaneOp::Shift { fraction, saturate } => self.variable_shift(sign, shape, (fraction, saturate), n, m),
        })
    }

    /// 要素ごとの差の絶対値。
    pub(super) fn distance(&mut self, sign: Sign, lane: Lane, a: V128, b: V128) -> V128 {
        let (most, least) = (self.extreme(true, sign, lane, a, b), self.extreme(false, sign, lane, a, b));
        self.both(VectorBin::Sub(width(lane)), most, least)
    }

    /// 要素ごとの積の下位。
    pub(super) fn product(&mut self, lane: Lane, a: V128, b: V128) -> V128 {
        match lane {
            Lane::B => {
                let wide = [Half::Low, Half::High].map(|half| self.both(VectorBin::MulLong(Sign::Unsigned, half, Short::B), a, b));
                self.arranged(lane, wide, |at| at.wrapping_mul(2))
            }
            Lane::H => self.both(VectorBin::MulWord, a, b),
            Lane::S => self.both(VectorBin::MulDword, a, b),
            Lane::D => self.both(VectorBin::MulQword, a, b),
        }
    }

    /// 二倍の積の上位の半分 (SQDMULH・SQRDMULH)。溢れるのは最小の値の二乗だけで、そのとき答えが最小の値になる。
    pub(super) fn double_high(&mut self, fraction: Fraction, shape: Shape, a: V128, b: V128) -> Option<V128> {
        let (narrow, lane) = (short(shape.lane)?, shape.lane.doubled());
        let add = VectorBin::Add(width(lane));
        let halves = [Half::Low, Half::High].map(|half| {
            let product = self.both(VectorBin::MulLong(Sign::Signed, half, narrow), a, b);
            let twice = self.both(add, product, product);
            if fraction == Fraction::Cut {
                return twice;
            }
            let bias = self.all(lane, 1u64.wrapping_shl(shape.lane.bits().wrapping_sub(1)));
            self.both(add, twice, bias)
        });
        let value = self.arranged(shape.lane, halves, |at| at.wrapping_mul(2).wrapping_add(1));
        Some(self.mended(shape, value))
    }

    /// 形の要素を一つに畳んだ値 (下位の要素)。
    pub(super) fn folded(&mut self, op: LaneOp, sign: Sign, shape: Shape, mut value: V128) -> Option<V128> {
        let mut step = small(shape.count).wrapping_shr(1);
        while step > 0 {
            let above = self.arranged(shape.lane, [value; 2], |at| at.wrapping_add(step));
            value = self.lanewise(op, sign, shape, [value, value, above])?;
            step = step.wrapping_shr(1);
        }
        Some(value)
    }

    /// 隣り合う要素の和を、二倍の幅の要素にする。
    pub(super) fn pair_sums(&mut self, sign: Sign, lane: Lane, n: V128) -> V128 {
        if let Some(tiny) = tiny(lane) {
            return self.each(VectorUn::AddPairs(sign, tiny), n);
        }
        let (to, bits) = (lane.doubled(), lane.bits());
        let raised = self.moved(Shift::Left, to, n, bits);
        let (firsts, seconds) = (self.right(sign, to, raised, bits, Fraction::Cut), self.right(sign, to, n, bits, Fraction::Cut));
        self.both(VectorBin::Add(width(to)), firsts, seconds)
    }
}
