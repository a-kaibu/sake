//! 要素を動かす命令・即値の命令と、値を計算しない浮動小数点の命令 (移動・絶対値・符号・選択) の持ち上げ。

use sake_arm64::Vreg;
use sake_arm64::fp::Precision;
use sake_arm64::inst::{Arrange, Float, FloatUnary, Lane, Permute, Shape};
use sake_arm64::Size;
use sake_cpu::inst::sse::Lane as Width;

use crate::build::Breadth;
use crate::ir::vector::{Half, Packed, VectorBin};
use crate::ir::{Bin, V128, Value};

use super::exec::ArmExec;
use super::vector::{full, size, small, width};

/// 値を計算しない (丸めも例外も無い) 浮動小数点の命令か。
///
/// # 契約
/// - 後: [`ArmExec::float`] が拒まない命令なら真 @test(the_arm64_reach_is_where_the_lifter_ends)
#[must_use]
pub(super) const fn lifted(inst: Float) -> bool {
    match inst {
        Float::Select { .. } => true,
        Float::Unary { op, .. } => match op {
            FloatUnary::Move | FloatUnary::Abs | FloatUnary::Neg => true,
            FloatUnary::Root
            | FloatUnary::Round { .. }
            | FloatUnary::Reciprocal
            | FloatUnary::ReciprocalRoot
            | FloatUnary::ReciprocalExponent
            | FloatUnary::Compare(_)
            | FloatUnary::ToFixed(..)
            | FloatUnary::FromFixed(_) => false,
        },
        Float::Lanes { .. }
        | Float::Pairs { .. }
        | Float::Across { .. }
        | Float::Fused { .. }
        | Float::Convert { .. }
        | Float::Compare { .. }
        | Float::ConditionalCompare { .. }
        | Float::ToGpr { .. }
        | Float::FromGpr { .. } => false,
    }
}

/// 精度の要素の幅。
///
/// # 契約
/// - 後: 同じビット数の幅
const fn lane_of(precision: Precision) -> Lane {
    match precision {
        Precision::Half => Lane::H,
        Precision::Single => Lane::S,
        Precision::Double => Lane::D,
    }
}

impl Breadth for Lane {
    ///
    /// 篩型で絞らない: 幅の表の値
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32 {
        self.bits()
    }
}

impl ArmExec<'_> {
    /// 要素を動かす命令と即値の命令。
    ///
    /// # 契約
    /// - 後: 参照実行器の arrange::execute と同じ @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn arrange(&mut self, inst: Arrange) {
        match inst {
            Arrange::Reverse { within, shape, rd, rn } => {
                let n = self.v(rn);
                // 塊の要素の数は 2 の冪なので、番号の下位のビットの反転になる。
                let last = size(within).checked_div(size(shape.lane)).unwrap_or(1).wrapping_sub(1);
                let value = self.arranged(shape.lane, [n; 2], |at| at ^ last);
                self.finish(shape, rd, value);
            }
            Arrange::Permute { op, shape, rd, rn, rm } => {
                let values = [self.v(rn), self.v(rm)];
                let whole = full(shape.lane);
                let value = match op {
                    Permute::Zip { high } => {
                        let start = if high { small(shape.count).wrapping_shr(1) } else { 0 };
                        self.arranged(shape.lane, values, |at| start.wrapping_add(at.wrapping_shr(1)).wrapping_add(if at & 1 == 0 { 0 } else { whole }))
                    }
                    Permute::Unzip { odd } => self.gathered(shape, values, |at| at.wrapping_mul(2).wrapping_add(u8::from(odd))),
                    Permute::Transpose { odd } => self.arranged(shape.lane, values, |at| (at & !1).wrapping_add(u8::from(odd)).wrapping_add(if at & 1 == 0 { 0 } else { whole })),
                };
                self.finish(shape, rd, value);
            }
            Arrange::Extract { from, shape, rd, rn, rm } => {
                let values = [self.v(rn), self.v(rm)];
                let value = self.gathered(shape, values, |at| at.wrapping_add(small(from)));
                self.finish(shape, rd, value);
            }
            Arrange::Table { registers, keep, shape, rd, rn, rm } => {
                let value = self.table(registers, keep.then_some(rd), rn, rm);
                self.finish(shape, rd, value);
            }
            Arrange::Duplicate { shape, rd, rn, index } => {
                let n = self.v(rn);
                let value = self.repeated(shape.lane, n, index);
                self.finish(shape, rd, value);
            }
            Arrange::FromGpr { shape, rd, rn } => {
                let element = self.reg(rn);
                let value = self.packed(Packed::Splat(width(shape.lane), element));
                self.finish(shape, rd, value);
            }
            Arrange::InsertGpr { lane, index, rd, rn } => {
                let element = self.reg(rn);
                self.insert(lane, index, rd, element);
            }
            Arrange::InsertLane { lane, index, rd, rn, from } => {
                let values = [self.v(rd), self.v(rn)];
                let whole = full(lane);
                let value = self.arranged(lane, values, |at| if at == small(index) { small(from).wrapping_add(whole) } else { at });
                self.set_v(rd, value);
            }
            Arrange::Immediate { value, rd } => {
                let value = self.constant(value);
                self.set_v(rd, value);
            }
            Arrange::LogicImmediate { clear, value, shape, rd } => {
                let (d, bits) = (self.v(rd), self.constant(value));
                let value = self.both(if clear { VectorBin::AndNot } else { VectorBin::Or }, d, bits);
                self.finish(shape, rd, value);
            }
            Arrange::ToGpr { sign, lane, index, rd, rn } => {
                let n = self.v(rn);
                let value = self.element(lane, index, n);
                match sign {
                    Some(size) => {
                        let value = self.b.sign_extend(lane, value);
                        self.set(rd, size, value);
                    }
                    None => self.set(rd, Size::X, value),
                }
            }
        }
    }

    /// `value` の `index` 番目の要素を、0 で広げた一語。
    ///
    /// # 契約
    /// - 後: 要素の値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 番号はどの値でも (形ごとに上限が違う)
    #[flux_rs::spec(fn(&mut Self, Lane, u32, V128) -> Value)]
    pub(super) fn element(&mut self, lane: Lane, index: u32, value: V128) -> Value {
        let at = index.wrapping_mul(lane.bits());
        let word = self.half(value, if at < 64 { Half::Low } else { Half::High });
        let down = self.b.bin_n(Bin::Shr, word, at % 64);
        self.b.bin_c(Bin::And, down, lane.cover())
    }

    /// `rd` の `index` 番目の要素を `element` の下位にする。
    ///
    /// # 契約
    /// - 後: 他の要素は前のまま
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (形ごとに上限が違う)
    #[flux_rs::spec(fn(&mut Self, Lane, u32, Vreg, Value))]
    pub(super) fn insert(&mut self, lane: Lane, index: u32, rd: Vreg, element: Value) {
        let all = self.packed(Packed::Splat(width(lane), element));
        let (old, whole) = (self.v(rd), full(lane));
        let value = self.arranged(lane, [old, all], |at| if at == small(index) { whole } else { at });
        self.set_v(rd, value);
    }

    /// 続くレジスタを一つの表として引く。`keep` があれば、表の外を指す所はそのレジスタの値のまま、無ければ 0。
    ///
    /// # 契約
    /// - 後: 参照実行器の表引きと同じバイト
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 数は 1 から 4 (解読の表の値)
    #[flux_rs::spec(fn(&mut Self, u32, Option<Vreg>, Vreg, Vreg) -> V128)]
    fn table(&mut self, registers: u32, keep: Option<Vreg>, rn: Vreg, rm: Vreg) -> V128 {
        let wanted = self.v(rm);
        let mut found = self.constant(0);
        for register in 0..registers {
            // 前のレジスタの番号は、引くと 16 以上へ回り、表引きで 0 になる。
            let before = self.all(Lane::B, u64::from(register.wrapping_mul(16)));
            let at = self.both(VectorBin::Sub(Width::B), wanted, before);
            let part = self.v(rn.after(register));
            let part = self.both(VectorBin::Swizzle, part, at);
            found = self.both(VectorBin::Or, found, part);
        }
        let Some(old) = keep else { return found };
        let last = self.all(Lane::B, u64::from(registers.wrapping_mul(16).wrapping_sub(1)));
        let outside = self.over(false, Lane::B, wanted, last);
        let old = self.v(old);
        self.packed(Packed::Pick(outside, [old, found]))
    }

    /// 値を計算しない浮動小数点の命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 ([`lifted`] が偽) なら `None`
    /// - 後: 参照実行器の float::execute と同じ @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn float(&mut self, inst: Float) -> Option<()> {
        match inst {
            Float::Unary { op, precision, count, rd, rn } => {
                let shape = Shape { lane: lane_of(precision), count };
                let n = self.v(rn);
                let sign = self.all(shape.lane, 1u64.wrapping_shl(shape.lane.bits().wrapping_sub(1)));
                let value = match op {
                    FloatUnary::Move => n,
                    FloatUnary::Abs => self.both(VectorBin::AndNot, n, sign),
                    FloatUnary::Neg => self.both(VectorBin::Xor, n, sign),
                    FloatUnary::Root
                    | FloatUnary::Round { .. }
                    | FloatUnary::Reciprocal
                    | FloatUnary::ReciprocalRoot
                    | FloatUnary::ReciprocalExponent
                    | FloatUnary::Compare(_)
                    | FloatUnary::ToFixed(..)
                    | FloatUnary::FromFixed(_) => return None,
                };
                self.finish(shape, rd, value);
            }
            Float::Select { precision, cond, rd, rn, rm } => {
                let holds = self.now.flags.holds(self.b, cond);
                let zero = self.b.c(0);
                let mask = self.b.bin(Bin::Sub, zero, holds);
                let mask = self.packed(Packed::Splat(Width::Q, mask));
                let values = [self.v(rn), self.v(rm)];
                let value = self.packed(Packed::Pick(mask, values));
                self.finish(Shape { lane: lane_of(precision), count: 1 }, rd, value);
            }
            Float::Lanes { .. }
            | Float::Pairs { .. }
            | Float::Across { .. }
            | Float::Fused { .. }
            | Float::Convert { .. }
            | Float::Compare { .. }
            | Float::ConditionalCompare { .. }
            | Float::ToGpr { .. }
            | Float::FromGpr { .. } => return None,
        }
        Some(())
    }
}
