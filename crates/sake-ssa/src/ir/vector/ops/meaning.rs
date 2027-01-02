//! 整数の要素ごとの演算が値に対して行うこと。

use sake_isa::{Operands, Sign};
use core::num::TryFromIntError;
use sake_cpu::inst::sse::{Int, Lane};
use crate::ir::vector::float::{Change, FloatBin, FloatUn, SIZES, lane_of};
use sake_cpu::sse::lanes::{count, int, lane, lanewise, signed, with_lane};
use super::{Half, Middle, Short, Tiny, VectorBin, VectorUn, WIDTHS};

/// 欄ごとに `each(欄の番号)` を置いた値。
pub(in crate::ir::vector) fn build<F: Fn(u32) -> u64>(width: Lane, each: F) -> u128 {
    let mut value = 0u128;
    for index in 0..count(width) {
        value = with_lane(value, width, index, each(index));
    }
    value
}

/// 欄 `index` を 64 ビットへ広げた値。
pub(super) fn widened(sign: Sign, value: u128, width: Lane, index: u32) -> u64 {
    let bits = lane(value, width, index);
    match sign {
        Sign::Signed => signed(width, bits).cast_unsigned(),
        Sign::Unsigned => bits,
    }
}

/// 半分 `half` の、倍の幅の欄 `index` に当たる欄の番号。
pub(super) const fn within(half: Half, doubled: Lane, index: u32) -> u32 {
    match half {
        Half::Low => index,
        Half::High => index.saturating_add(count(doubled)),
    }
}

/// 符号の見方の両方。
pub(super) const SIGNS: [Sign; 2] = [Sign::Signed, Sign::Unsigned];

/// 半分の両方。
pub(super) const HALVES: [Half; 2] = [Half::Low, Half::High];

impl VectorBin {
    /// 全ての演算 (欄の幅・符号・半分の組を一つずつ)。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ @test(vector_nodes_mean_what_the_lane_functions_compute)
    pub fn every() -> impl Iterator<Item = VectorBin> {
        use VectorBin as B;
        let plain = [B::And, B::AndNot, B::Or, B::Xor, B::MulWord, B::MulDword, B::MulQword, B::MulAdd, B::Swizzle];
        let lanes = WIDTHS.into_iter().flat_map(|width| [B::Add(width), B::Sub(width), B::Equal(width), B::Greater(width)]);
        let short = Short::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| [B::Min(sign, width), B::Max(sign, width)])).flatten();
        let above = Short::ALL.map(B::GreaterUnsigned);
        let clamped = Tiny::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| [B::AddClamped(sign, width), B::SubClamped(sign, width)])).flatten();
        let average = Tiny::ALL.map(B::Average);
        let long = Short::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| HALVES.map(|half| B::MulLong(sign, half, width)))).flatten();
        let narrow = Middle::ALL.into_iter().flat_map(|from| SIGNS.map(|sign| B::Narrow(sign, from)));
        let float = FloatBin::every().flat_map(|op| SIZES.map(|size| B::Float(op, size)));
        plain.into_iter().chain(lanes).chain(short).chain(above).chain(clamped).chain(average).chain(long).chain(narrow).chain(float)
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 演算の値 (欄ごとの計算は参照実行器の欄の関数と同じ) @test(vector_nodes_mean_what_the_lane_functions_compute) @test(sake-wasm::differential wide_vector::every_vector_operation_runs_the_same_in_wasm)
    #[must_use]
    pub fn apply(self, Operands { a, b }: Operands<u128>) -> u128 {
        let by = |op: Int, width: Lane| lanewise(width, Operands { a, b }, |x, y| int(op, width, Operands { a: x, b: y }));
        match self {
            VectorBin::And => a & b,
            VectorBin::AndNot => a & !b,
            VectorBin::Or => a | b,
            VectorBin::Xor => a ^ b,
            VectorBin::Add(width) => by(Int::Add, width),
            VectorBin::Sub(width) => by(Int::Sub, width),
            VectorBin::MulWord => by(Int::MulLow, Lane::W),
            VectorBin::MulDword => by(Int::MulLow, Lane::D),
            VectorBin::MulQword => by(Int::MulLow, Lane::Q),
            VectorBin::Equal(width) => by(Int::Equal, width),
            VectorBin::Greater(width) => by(Int::Greater, width),
            VectorBin::GreaterUnsigned(width) => lanewise(width.lane(), Operands { a, b }, |x, y| if x > y { u64::MAX } else { 0 }),
            VectorBin::Min(Sign::Signed, width) => by(Int::MinSigned, width.lane()),
            VectorBin::Min(Sign::Unsigned, width) => by(Int::MinUnsigned, width.lane()),
            VectorBin::Max(Sign::Signed, width) => by(Int::MaxSigned, width.lane()),
            VectorBin::Max(Sign::Unsigned, width) => by(Int::MaxUnsigned, width.lane()),
            VectorBin::AddClamped(Sign::Signed, width) => by(Int::AddSigned, width.lane()),
            VectorBin::AddClamped(Sign::Unsigned, width) => by(Int::AddUnsigned, width.lane()),
            VectorBin::SubClamped(Sign::Signed, width) => by(Int::SubSigned, width.lane()),
            VectorBin::SubClamped(Sign::Unsigned, width) => by(Int::SubUnsigned, width.lane()),
            VectorBin::Average(width) => by(Int::Average, width.lane()),
            VectorBin::MulLong(sign, half, width) => build(width.doubled(), |index| {
                let at = within(half, width.doubled(), index);
                widened(sign, a, width.lane(), at).wrapping_mul(widened(sign, b, width.lane(), at))
            }),
            VectorBin::Narrow(sign, from) => build(from.halved(), |index| {
                let (value, at) = match index.checked_sub(count(from.lane())) {
                    None => (a, index),
                    Some(at) => (b, at),
                };
                let x = signed(from.lane(), lane(value, from.lane(), at));
                let top = 1i64.wrapping_shl(from.halved().bits());
                let (min, max) = match sign {
                    Sign::Signed => (0i64.wrapping_sub(top >> 1), (top >> 1).wrapping_sub(1)),
                    Sign::Unsigned => (0, top.wrapping_sub(1)),
                };
                x.max(min).min(max).cast_unsigned()
            }),
            VectorBin::MulAdd => build(Lane::D, |index| {
                let product = |at: u32| widened(Sign::Signed, a, Lane::W, at).wrapping_mul(widened(Sign::Signed, b, Lane::W, at));
                let first = index.wrapping_mul(2);
                product(first).wrapping_add(product(first.wrapping_add(1)))
            }),
            VectorBin::Float(op, size) => lanewise(lane_of(size), Operands { a, b }, |x, y| op.apply(size, x, y)),
            VectorBin::Swizzle => build(Lane::B, |index| match u32::try_from(lane(b, Lane::B, index)) {
                Ok(at) => lane(a, Lane::B, at),
                Err(TryFromIntError { .. }) => 0,
            }),
        }
    }
}

impl VectorUn {
    /// 全ての演算 (欄の幅・符号・半分の組を一つずつ)。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ @test(vector_nodes_mean_what_the_lane_functions_compute)
    pub fn every() -> impl Iterator<Item = VectorUn> {
        use VectorUn as U;
        let lanes = WIDTHS.into_iter().flat_map(|width| [U::Abs(width), U::Neg(width)]);
        let extend = Short::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| HALVES.map(|half| U::Extend(sign, half, width)))).flatten();
        let pairs = Tiny::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| U::AddPairs(sign, width)));
        let float = FloatUn::every().flat_map(|op| SIZES.map(|size| U::Float(op, size)));
        [U::Not, U::CountOnes].into_iter().chain(lanes).chain(extend).chain(pairs).chain(float).chain(Change::every().map(U::Change))
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 演算の値 @test(vector_nodes_mean_what_the_lane_functions_compute) @test(sake-wasm::differential wide_vector::every_vector_operation_runs_the_same_in_wasm)
    #[must_use]
    pub fn apply(self, a: u128) -> u128 {
        match self {
            VectorUn::Not => !a,
            VectorUn::Abs(width) => build(width, |index| signed(width, lane(a, width, index)).unsigned_abs()),
            VectorUn::Neg(width) => build(width, |index| 0u64.wrapping_sub(lane(a, width, index))),
            VectorUn::CountOnes => build(Lane::B, |index| u64::from(lane(a, Lane::B, index).count_ones())),
            VectorUn::Extend(sign, half, width) => build(width.doubled(), |index| widened(sign, a, width.lane(), within(half, width.doubled(), index))),
            VectorUn::Float(op, size) => lanewise(lane_of(size), Operands { a, b: 0 }, |x, _| op.apply(size, x)),
            VectorUn::Change(change) => change.apply(a),
            VectorUn::AddPairs(sign, width) => build(width.doubled(), |index| {
                let first = index.wrapping_mul(2);
                widened(sign, a, width.lane(), first).wrapping_add(widened(sign, a, width.lane(), first.wrapping_add(1)))
            }),
        }
    }
}
