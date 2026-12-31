//! 浮動小数点の命令の持ち上げ。
//!
//! FPSR の印を変えない計算だけを、Wasm の SIMD の演算で行う ([`Floats`])。丸めが最も近い値で非正規化数をそのまま計算する FPCR でないか、
//! 不正確の印 (IXC) が立っているという仮定が外れていれば、命令の前で抜ける ([`ArmExec::plain`]・[`ArmExec::steady`])。立っていない
//! という仮定 ([`crate::Rounding::Exact`]) では、誤差のある計算の前で抜ける ([`Lossless`])。NaN は、NaN の答えと無効の印の
//! 決まりが CPU ごとに違うので、入力でも結果でも抜ける。比較・最大・最小と正確な変換は、NaN でなければ印に関わらない。
//! 見積もりの命令 (FRECPE・FRSQRTE・FRECPX) は、答えが印を立てない正規化数になる入力だけをブロックの中で求める。
//! 半精度は変換だけがあり (Armv8.0-A に計算の命令は無い)、欄のビットから求める ([`ArmExec::widen_half`]・[`ArmExec::narrow_half`])。

use sake_arm64::fp::{Precision, Rounding};
use sake_arm64::inst::{Float, FloatUnary, Lane, Shape};
use sake_cpu::ieee::Size;

use crate::exact::lossless::Lossless;
use crate::exact::{Extent, Floats, Settled};
use crate::ir::vector::{Packed, VectorBin};
use crate::ir::{Bin, Node, V128, Value};

use super::Effect;
use super::exec::ArmExec;
use super::vector::{sign, small};

mod arithmetic;
mod convert;
mod estimate;
mod half;
mod unary;

/// FPCR の、既定では 0 の欄: 丸めの向き (22・23)、非正規化数を 0 にする印 (24)、半精度の別の形式の印 (26)。
const UNUSUAL: u64 = 0x05C0_0000;
/// FPSR の不正確の印 (IXC)。
const INEXACT: u64 = 0x10;

impl Floats for ArmExec<'_> {
    const DENORMALS_SIGNAL: bool = false;

    fn packed(&mut self, op: Packed) -> Value {
        self.b.intern(Node::Packed(op))
    }

    fn made(&self, value: V128) -> Option<Packed> {
        self.b.packed(value.0)
    }

    #[flux_rs::spec(fn(&mut Self, Value, u64) -> ())]
    fn leave_unless(&mut self, mask: Value, cover: u64) {
        self.b.leave_unless(mask, cover, |when| Effect::Leave { when });
    }

    fn settled(&mut self) -> &mut Settled {
        self.settled
    }
}

/// 計算する形式の大きさ。
const fn size_of(precision: Precision) -> Option<Size> {
    match precision {
        Precision::Half => None,
        Precision::Single => Some(Size::Single),
        Precision::Double => Some(Size::Double),
    }
}

/// 持ち上げる命令か。
///
/// # 契約
/// - 後: [`ArmExec::float`] が拒まない命令なら真 @test(the_arm64_reach_is_where_the_lifter_ends)
#[must_use]
pub(super) const fn lifted(inst: Float) -> bool {
    match inst {
        Float::Select { .. } | Float::Convert { .. } => true,
        Float::Unary { op, precision, .. } => match op {
            FloatUnary::Move | FloatUnary::Abs | FloatUnary::Neg => true,
            FloatUnary::Reciprocal
            | FloatUnary::ReciprocalRoot
            | FloatUnary::ReciprocalExponent
            | FloatUnary::Root
            | FloatUnary::Round { .. }
            | FloatUnary::Compare(_)
            | FloatUnary::ToFixed(..)
            | FloatUnary::FromFixed(_) => size_of(precision).is_some(),
        },
        Float::Lanes { precision, .. }
        | Float::Pairs { precision, .. }
        | Float::Across { precision, .. }
        | Float::Fused { precision, .. }
        | Float::Compare { precision, .. }
        | Float::ConditionalCompare { precision, .. }
        | Float::ToGpr { precision, .. }
        | Float::FromGpr { precision, .. } => size_of(precision).is_some(),
    }
}

/// 2 の `power` 乗のビット。
const fn power_of_two(size: Size, power: i32) -> u64 {
    let (bias, fraction) = match size {
        Size::Single => (127i32, 23),
        Size::Double => (1023, 52),
    };
    let [low, high, ..] = bias.wrapping_add(power).to_le_bytes();
    u64::from_le_bytes([low, high, 0, 0, 0, 0, 0, 0]).wrapping_shl(fraction)
}

/// 計算の形: 大きさ、要素の並び、計算する欄。
#[derive(Clone, Copy)]
struct Form {
    size: Size,
    shape: Shape,
    extent: Extent,
}

impl Form {
    /// 形式 `precision` の `count` 個の要素の形。
    fn new(precision: Precision, count: u32) -> Option<Form> {
        let shape = Shape { lane: Lane::of(precision), count };
        size_of(precision).map(|size| Form { size, shape, extent: if count == 1 { Extent::Low } else { Extent::All } })
    }
}

impl ArmExec<'_> {
    /// 浮動小数点の命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 ([`lifted`] が偽) なら `None`
    /// - 後: 参照実行器の float::execute と同じ。FPSR の印を変えうるか NaN が関わるなら、命令の前で抜ける作用を足す @test(arm64_blocks_and_their_rewrites_match_the_reference) @test(arm64_floats_match_the_reference_at_the_edges)
    pub(super) fn float(&mut self, inst: Float) -> Option<()> {
        match inst {
            Float::Lanes { op, precision, count, rd, rn, rm } => {
                let form = Form::new(precision, count)?;
                let values = [self.v(rd), self.v(rn), self.second(form.shape.lane, rm)];
                let value = self.float_binary(op, form, values);
                self.finish(form.shape, rd, value);
            }
            Float::Pairs { op, precision, count, rd, rn, rm } => {
                let form = Form::new(precision, count)?;
                let values = [self.v(rn), self.v(rm)];
                let [first, second] = [0u8, 1].map(|odd| self.gathered(form.shape, values, |at| at.wrapping_mul(2).wrapping_add(odd)));
                let value = self.float_binary(op, form, [first, first, second]);
                self.finish(form.shape, rd, value);
            }
            Float::Across { op, precision, count, rd, rn } => {
                let mut value = self.v(rn);
                let mut left = small(count);
                while left > 1 {
                    left = left.wrapping_shr(1);
                    let kept = left.wrapping_sub(1);
                    let [first, second] = [0u8, 1].map(|odd| self.arranged(Lane::of(precision), [value; 2], |at| (at & kept).wrapping_mul(2).wrapping_add(odd)));
                    let form = Form::new(precision, u32::from(left))?;
                    value = self.float_binary(op, form, [first, first, second]);
                }
                self.finish(Shape { lane: Lane::of(precision), count: 1 }, rd, value);
            }
            Float::Fused { precision, negate_product, negate_addend, rd, rn, rm, ra } => {
                let value = self.fused_multiply(Form::new(precision, 1)?, [negate_product, negate_addend], [rn, rm, ra]);
                self.finish(Shape { lane: Lane::of(precision), count: 1 }, rd, value);
            }
            Float::Unary { op, precision, count, rd, rn } => {
                let shape = Shape { lane: Lane::of(precision), count };
                let n = self.v(rn);
                let value = match (Form::new(precision, count), op) {
                    (Some(form), _) => self.float_unary(op, form, n)?,
                    (None, FloatUnary::Move) => n,
                    (None, FloatUnary::Abs | FloatUnary::Neg) => {
                        let sign = self.all(shape.lane, precision.sign());
                        self.both(if op == FloatUnary::Abs { VectorBin::AndNot } else { VectorBin::Xor }, n, sign)
                    }
                    (
                        None,
                        FloatUnary::Root
                        | FloatUnary::Round { .. }
                        | FloatUnary::Reciprocal
                        | FloatUnary::ReciprocalRoot
                        | FloatUnary::ReciprocalExponent
                        | FloatUnary::Compare(_)
                        | FloatUnary::ToFixed(..)
                        | FloatUnary::FromFixed(_),
                    ) => return None,
                };
                self.finish(shape, rd, value);
            }
            Float::Convert { from: Precision::Half, to, rounding: None, count, high, rd, rn } => self.widen_half(Form::new(to, count)?, high, rd, rn),
            Float::Convert { from, to: Precision::Half, rounding: None, count, high, rd, rn } => self.narrow_half(Form::new(from, count)?, high, rd, rn),
            Float::Convert { from, to, rounding, count, high, rd, rn } => {
                let (source, form) = (size_of(from)?, Form::new(to, count)?);
                // 丸め方を命令が決めるのは、倍精度から単精度へ奇数へ丸める FCVTXN だけ。
                let odd = match rounding {
                    None => false,
                    Some(Rounding::Odd) => true,
                    Some(Rounding::Nearest | Rounding::Up | Rounding::Down | Rounding::Zero | Rounding::Away) => return None,
                };
                self.plain();
                let n = self.v(rn);
                match source {
                    Size::Single => {
                        let n = if high { self.repeated(Lane::D, n, 1) } else { n };
                        let value = self.promoted(form.extent, n);
                        self.finish(form.shape, rd, value);
                    }
                    Size::Double => {
                        self.steady();
                        let value = self.demoted(form.extent, n);
                        self.kept_narrow(form.extent, n, value);
                        let value = if odd { self.toward_odd(n, value) } else { value };
                        self.set_narrow(form.shape, high, rd, value);
                    }
                }
            }
            Float::Compare { precision, rn, rm, signal: _ } => {
                let form = Form::new(precision, 1)?;
                let m = match rm {
                    Some(rm) => self.v(rm),
                    None => self.every(form.size, 0),
                };
                self.float_flags(form, [self.v(rn), m]);
            }
            Float::ConditionalCompare { precision, cond, rn, rm, otherwise, signal: _ } => {
                let form = Form::new(precision, 1)?;
                let holds = self.now.flags.holds(self.b, cond);
                self.float_flags(form, [self.v(rn), self.v(rm)]);
                self.now.flags.unless(self.b, holds, otherwise);
            }
            Float::Select { precision, cond, rd, rn, rm } => {
                let holds = self.now.flags.holds(self.b, cond);
                let zero = self.b.c(0);
                let mask = self.b.bin(Bin::Sub, zero, holds);
                let mask = self.packed(Packed::Splat(sake_cpu::inst::sse::Lane::Q, mask));
                let value = self.packed(Packed::Pick(mask, [self.v(rn), self.v(rm)]));
                self.finish(Shape { lane: Lane::of(precision), count: 1 }, rd, value);
            }
            Float::ToGpr { precision, to, rounding, rd, rn } => {
                let form = Form::new(precision, 1)?;
                let n = self.v(rn);
                let whole = self.fixed(form, n, to, rounding)?;
                let value = self.b.intern(Node::Packed(Packed::ToWord(sign(to.signed), form.size, whole)));
                self.set(rd, to.size, value);
            }
            Float::FromGpr { precision, from, rd, rn } => {
                let form = Form::new(precision, 1)?;
                self.integer_to_float(form, from, rd, rn);
            }
        }
        Some(())
    }
}
