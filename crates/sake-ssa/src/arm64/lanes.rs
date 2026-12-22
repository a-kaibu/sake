//! 要素ごとの整数の命令の持ち上げ。意味は参照実行器 (sake-arm64 の `exec/vector.rs` と `simd`) と同じ。

use sake_arm64::Vreg;
use sake_arm64::bits::ones;
use sake_arm64::inst::{AddSub, Lane, LaneOp, LaneUnary, LongOp, Saturate, Second, Shape, ShiftOp, Vector, VectorLogic, ZeroTest};
use sake_cpu::inst::sse::Shift;

use crate::ir::V128;
use crate::ir::vector::{Half, Packed, Short, VectorBin, VectorUn};

use super::exec::ArmExec;
use super::vector::{doubled, short, sign, small, tiny, width};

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
///
/// # 契約
/// - 後: `lane` の要素ごとの足し算か引き算
const fn add_or_sub(op: AddSub, lane: Lane) -> VectorBin {
    match op {
        AddSub::Add => VectorBin::Add(width(lane)),
        AddSub::Sub => VectorBin::Sub(width(lane)),
    }
}

/// 元の値の、どちらの半分を使うか。
///
/// # 契約
/// - 後: 真なら上位
pub(super) const fn side(high: bool) -> Half {
    if high { Half::High } else { Half::Low }
}

impl ArmExec<'_> {
    /// 要素ごとの整数の命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 ([`lifted`] が偽) なら `None`
    /// - 後: 参照実行器の vector::execute と同じ @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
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
    ///
    /// # 契約
    /// - 後: `rd` は、形の外を 0 にした `value`
    /// - 変える: self
    pub(super) fn finish(&mut self, shape: Shape, rd: Vreg, value: V128) {
        let value = self.cut_to(shape, value);
        self.set_v(rd, value);
    }

    /// 幅を半分にした答え (下位の 64 ビット) を書く。`high` なら `rd` の上位へ書いて下位を残す。
    ///
    /// # 契約
    /// - 後: 参照実行器の set_narrow と同じ
    /// - 変える: self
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
    ///
    /// # 契約
    /// - 後: レジスタの値か、一つの要素を並べた値
    /// - 変える: self.b
    pub(super) fn second(&mut self, lane: Lane, rm: Second) -> V128 {
        match rm {
            Second::All(rm) => self.v(rm),
            Second::One(rm, index) => {
                let whole = self.v(rm);
                self.repeated(lane, whole, index)
            }
        }
    }

    /// # 契約
    /// - 後: 128 ビットの論理演算の値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, VectorLogic, [Vreg; 3]) -> V128)]
    fn vector_logic(&mut self, op: VectorLogic, registers: [Vreg; 3]) -> V128 {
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
    ///
    /// # 契約
    /// - 拒む: 持ち上げない演算なら `None`
    /// - 後: 形の中の要素が `simd::binary` と同じ値。飽和した要素があれば飽和の印
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, LaneOp, bool, Shape, [V128; 3]) -> Option<V128>)]
    fn lanewise(&mut self, op: LaneOp, signed: bool, shape: Shape, [d, n, m]: [V128; 3]) -> Option<V128> {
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
            LaneOp::HalvingAdd { round } => match tiny(lane) {
                Some(tiny) if round && !signed => self.both(VectorBin::Average(tiny), n, m),
                Some(_) | None => {
                    let apart = self.both(VectorBin::Xor, n, m);
                    let apart = self.right(signed, lane, apart, 1, false);
                    let shared = self.both(if round { VectorBin::Or } else { VectorBin::And }, n, m);
                    self.both(if round { VectorBin::Sub(width(lane)) } else { add }, shared, apart)
                }
            },
            // a − b = (a ^ b) − 2 (!a & b)。
            LaneOp::HalvingSub => {
                let apart = self.both(VectorBin::Xor, n, m);
                let apart = self.right(signed, lane, apart, 1, false);
                let borrowed = self.both(VectorBin::AndNot, m, n);
                self.both(VectorBin::Sub(width(lane)), apart, borrowed)
            }
            LaneOp::SaturatingAdd => self.clamped(true, signed, shape, n, m),
            LaneOp::SaturatingSub => self.clamped(false, signed, shape, n, m),
            LaneOp::Greater => self.over(signed, lane, n, m),
            LaneOp::GreaterEqual => {
                let below = self.over(signed, lane, m, n);
                self.each(VectorUn::Not, below)
            }
            LaneOp::Equal => self.both(VectorBin::Equal(width(lane)), n, m),
            LaneOp::Test => {
                let (shared, zero) = (self.both(VectorBin::And, n, m), self.constant(0));
                self.differs(lane, shared, zero)
            }
            LaneOp::Max => self.extreme(true, signed, lane, n, m),
            LaneOp::Min => self.extreme(false, signed, lane, n, m),
            LaneOp::Difference => self.distance(signed, lane, n, m),
            LaneOp::DifferenceAdd => {
                let distance = self.distance(signed, lane, n, m);
                self.both(add, d, distance)
            }
            LaneOp::DoubleMulHigh { round } => self.double_high(round, shape, n, m)?,
            LaneOp::PolyMul | LaneOp::Shift { .. } => return None,
        })
    }

    /// # 契約
    /// - 後: 要素ごとの差の絶対値
    /// - 変える: self.b
    fn distance(&mut self, signed: bool, lane: Lane, a: V128, b: V128) -> V128 {
        let (most, least) = (self.extreme(true, signed, lane, a, b), self.extreme(false, signed, lane, a, b));
        self.both(VectorBin::Sub(width(lane)), most, least)
    }

    /// 要素ごとの積の下位。
    ///
    /// # 契約
    /// - 後: 要素の幅で切った積
    /// - 変える: self.b
    fn product(&mut self, lane: Lane, a: V128, b: V128) -> V128 {
        match lane {
            Lane::B => {
                let wide = [Half::Low, Half::High].map(|half| self.both(VectorBin::MulLong(sign(false), half, Short::B), a, b));
                self.arranged(lane, wide, |at| at.wrapping_mul(2))
            }
            Lane::H => self.both(VectorBin::MulWord, a, b),
            Lane::S => self.both(VectorBin::MulDword, a, b),
            Lane::D => self.both(VectorBin::MulQword, a, b),
        }
    }

    /// 二倍の積の上位の半分 (SQDMULH・SQRDMULH)。溢れるのは最小の値の二乗だけで、そのとき答えが最小の値になる。
    ///
    /// # 契約
    /// - 拒む: 64 ビットの要素なら `None`
    /// - 後: 飽和した上位の半分。飽和した要素があれば飽和の印
    /// - 変える: self
    fn double_high(&mut self, round: bool, shape: Shape, a: V128, b: V128) -> Option<V128> {
        let (narrow, lane) = (short(shape.lane)?, shape.lane.doubled());
        let add = VectorBin::Add(width(lane));
        let halves = [Half::Low, Half::High].map(|half| {
            let product = self.both(VectorBin::MulLong(sign(true), half, narrow), a, b);
            let twice = self.both(add, product, product);
            if !round {
                return twice;
            }
            let bias = self.all(lane, 1u64.wrapping_shl(shape.lane.bits().wrapping_sub(1)));
            self.both(add, twice, bias)
        });
        let value = self.arranged(shape.lane, halves, |at| at.wrapping_mul(2).wrapping_add(1));
        Some(self.mended(shape, value))
    }

    /// 形の要素を一つに畳んだ値 (下位の要素)。
    ///
    /// # 契約
    /// - 前: `op` は順序に依らない (足し算・最大・最小) @caller
    /// - 拒む: 持ち上げない演算なら `None`
    /// - 後: 一番下の要素が、形の全ての要素を畳んだ値
    /// - 変える: self
    fn folded(&mut self, op: LaneOp, signed: bool, shape: Shape, mut value: V128) -> Option<V128> {
        let mut step = small(shape.count).wrapping_shr(1);
        while step > 0 {
            let above = self.arranged(shape.lane, [value; 2], |at| at.wrapping_add(step));
            value = self.lanewise(op, signed, shape, [value, value, above])?;
            step = step.wrapping_shr(1);
        }
        Some(value)
    }

    /// 隣り合う要素の和を、二倍の幅の要素にする。
    ///
    /// # 契約
    /// - 前: `lane` は 64 ビットより狭い @caller
    /// - 後: 二倍の幅の要素ごとの、二つの要素の和
    /// - 変える: self.b
    fn pair_sums(&mut self, signed: bool, lane: Lane, n: V128) -> V128 {
        if let Some(tiny) = tiny(lane) {
            return self.each(VectorUn::AddPairs(sign(signed), tiny), n);
        }
        let (to, bits) = (lane.doubled(), lane.bits());
        let raised = self.moved(Shift::Left, to, n, bits);
        let (firsts, seconds) = (self.right(signed, to, raised, bits, false), self.right(signed, to, n, bits, false));
        self.both(VectorBin::Add(width(to)), firsts, seconds)
    }

    /// 元の半分の要素を、二倍の幅へ広げる。
    ///
    /// # 契約
    /// - 拒む: 64 ビットの要素なら `None`
    /// - 後: 符号の有無に従って広げた要素
    /// - 変える: self.b
    fn widened_half(&mut self, signed: bool, lane: Lane, high: bool, n: V128) -> Option<V128> {
        Some(self.each(VectorUn::Extend(sign(signed), side(high), short(lane)?), n))
    }

    /// 答えの要素が二倍の幅の演算 (`d` は前の値)。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない演算か、64 ビットの要素なら `None`
    /// - 後: 形の中の要素が `simd::long` と同じ値。飽和した要素があれば飽和の印
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, LongOp, bool, Shape, bool, [V128; 3]) -> Option<V128>)]
    fn long(&mut self, op: LongOp, signed: bool, shape: Shape, high: bool, [d, n, m]: [V128; 3]) -> Option<V128> {
        let to = doubled(shape);
        let add = VectorBin::Add(width(to.lane));
        let product = VectorBin::MulLong(sign(signed), side(high), short(shape.lane)?);
        Some(match op {
            LongOp::AddSub(op) => {
                let (n, m) = (self.widened_half(signed, shape.lane, high, n)?, self.widened_half(signed, shape.lane, high, m)?);
                self.both(add_or_sub(op, to.lane), n, m)
            }
            LongOp::Difference | LongOp::DifferenceAdd => {
                // 差の絶対値は、符号なしの元の幅に収まる。
                let distance = self.distance(signed, shape.lane, n, m);
                let distance = self.widened_half(false, shape.lane, high, distance)?;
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
                    LongOp::DoubleMulAccumulate(op) => self.clamped(op == AddSub::Add, true, to, d, twice),
                    LongOp::DoubleMul | LongOp::AddSub(_) | LongOp::Difference | LongOp::DifferenceAdd | LongOp::Mul | LongOp::MulAccumulate(_) | LongOp::PolyMul => twice,
                }
            }
            LongOp::PolyMul => return None,
        })
    }

    /// 要素ごとの単項の演算。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない演算なら `None`
    /// - 後: 形の中の要素が `simd::unary` と同じ値。飽和した要素があれば飽和の印
    /// - 変える: self
    fn lane_unary(&mut self, op: LaneUnary, shape: Shape, n: V128) -> Option<V128> {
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
                let over = self.over(true, lane, a, b);
                match test {
                    ZeroTest::GreaterEqual | ZeroTest::LessEqual => self.each(VectorUn::Not, over),
                    ZeroTest::Greater | ZeroTest::Less | ZeroTest::Equal => over,
                }
            }
            LaneUnary::LeadingSigns | LaneUnary::LeadingZeros | LaneUnary::AddMixed { .. } | LaneUnary::Reciprocal | LaneUnary::ReciprocalRoot => return None,
        })
    }

    /// 要素ごとの、即値のシフト。
    ///
    /// # 契約
    /// - 後: 形の中の要素が `simd::shift` と同じ値。飽和した要素があれば飽和の印
    /// - 変える: self
    ///
    /// 篩型で絞らない: 量の上限は要素の幅ごとに違う
    #[flux_rs::spec(fn(&mut Self, ShiftOp, u32, Shape, V128, V128) -> V128)]
    fn lane_shift(&mut self, op: ShiftOp, amount: u32, shape: Shape, old: V128, n: V128) -> V128 {
        let lane = shape.lane;
        match op {
            ShiftOp::Right { signed, round, accumulate } => {
                let value = self.right(signed, lane, n, amount, round);
                if accumulate { self.both(VectorBin::Add(width(lane)), old, value) } else { value }
            }
            ShiftOp::RightInsert | ShiftOp::LeftInsert => {
                let (value, written) = if op == ShiftOp::RightInsert {
                    (self.right(false, lane, n, amount, false), ones(lane.bits().wrapping_sub(amount)))
                } else {
                    (self.moved(Shift::Left, lane, n, amount), !ones(amount))
                };
                let written = self.all(lane, written);
                self.packed(Packed::Pick(written, [value, old]))
            }
            ShiftOp::Left => self.moved(Shift::Left, lane, n, amount),
            ShiftOp::LeftSaturate(Saturate { from_signed, to_signed }) => {
                let value = self.moved(Shift::Left, lane, n, amount);
                // 戻して元の値にならなければ溢れた。符号なしへの飽和では、負の値も溢れる。
                let back = self.right(to_signed, lane, value, amount, false);
                let over = self.differs(lane, back, n);
                if to_signed {
                    self.raise(shape, over);
                    let end = self.end_of(lane, n);
                    return self.packed(Packed::Pick(over, [end, value]));
                }
                let full = self.both(VectorBin::Or, value, over);
                if !from_signed {
                    self.raise(shape, over);
                    return full;
                }
                let negative = self.right(true, lane, n, lane.bits(), false);
                let over = self.both(VectorBin::Or, over, negative);
                self.raise(shape, over);
                self.both(VectorBin::AndNot, full, negative)
            }
        }
    }

    /// 二倍の幅の要素 `value` を、`shape` の要素に収まる範囲へ飽和させる (幅はまだ縮めない)。
    ///
    /// # 契約
    /// - 後: 飽和した値。範囲の外の要素があれば飽和の印
    /// - 変える: self
    fn within(&mut self, kind: Saturate, shape: Shape, value: V128) -> V128 {
        let (from, bits) = (doubled(shape), shape.lane.bits());
        let top = if kind.to_signed { ones(bits.wrapping_sub(1)) } else { ones(bits) };
        let most = self.all(from.lane, top);
        let mut kept = self.extreme(false, kind.from_signed, from.lane, value, most);
        if kind.from_signed {
            let least = self.all(from.lane, if kind.to_signed { !top } else { 0 });
            kept = self.extreme(true, true, from.lane, kept, least);
        }
        let over = self.differs(from.lane, kept, value);
        self.raise(from, over);
        kept
    }
}
