//! 要素ごとの整数と小数の演算。

use sake_isa::Sign;
use sake_x64::inst::sse::{Binary, Lane, Shift};
use sake_cpu::inst::sse::{Bits, Int, Mix};
use crate::exact::Floats;
use crate::ir::vector::{Half, Middle, Packed, Short, Tiny, VectorBin, VectorUn};
use crate::ir::{Bin, Value, V128};
use crate::x64::exec::Exec;
use super::{lanes, short, shuffle, tiny, unpack};

impl Exec<'_> {
    /// 全ての欄を `by` (64 ビット、欄の幅以上なら論理は 0、算術は符号) だけずらした値。
    ///
    /// # 契約
    /// - 後: 参照実行器の欄のシフトと同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn shifted(&mut self, op: Shift, lane: Lane, a: V128, by: Value) -> V128 {
        let bits = lane.bits();
        let fits = self.b.bin_n(Bin::Ult, by, bits);
        if op == Shift::Arithmetic {
            let most = self.b.c(u64::from(bits.wrapping_sub(1)));
            let by = self.b.select(fits, by, most);
            return self.vector(Packed::Shift(op, lane, a, by));
        }
        let moved = self.vector(Packed::Shift(op, lane, a, by));
        let zero = self.b.c(0);
        let kept = self.b.bin(Bin::Sub, zero, fits);
        let mask = self.vector(Packed::Splat(Lane::Q, kept));
        self.lanewise(VectorBin::And, moved, mask)
    }

    /// 二つの XMM の演算。
    ///
    /// # 契約
    /// - 拒む: 浮動小数点の演算 ([`crate::x64::float`] が写す) と、SSE2 に無い幅の組なら `None`
    /// - 後: 参照実行器の演算と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn binary(&mut self, op: Binary, a: V128, b: V128) -> Option<V128> {
        Some(match op {
            Binary::Bits(Bits::And) => self.lanewise(VectorBin::And, a, b),
            Binary::Bits(Bits::AndNot) => self.lanewise(VectorBin::AndNot, b, a),
            Binary::Bits(Bits::Or) => self.lanewise(VectorBin::Or, a, b),
            Binary::Bits(Bits::Xor) => self.lanewise(VectorBin::Xor, a, b),
            Binary::Int(op, lane) => return self.int(op, lane, a, b),
            Binary::Mix(op) => return self.mix(op, a, b),
            Binary::Shift(op, lane) => {
                let by = self.half(b, Half::Low);
                self.shifted(op, lane, a, by)
            }
            Binary::Shuffle(kind, imm) => self.vector(Packed::Shuffle([a, b], shuffle(kind, imm))),
            Binary::Float(..) | Binary::Resize(_) | Binary::Convert(_) | Binary::Sse3(_) => return None,
        })
    }

    /// 欄ごとの整数の演算。
    ///
    /// # 契約
    /// - 拒む: SSE2 に無い幅の組なら `None`
    /// - 後: 参照実行器の欄の演算と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn int(&mut self, op: Int, lane: Lane, a: V128, b: V128) -> Option<V128> {
        let op = match op {
            Int::Add => VectorBin::Add(lane),
            Int::Sub => VectorBin::Sub(lane),
            Int::AddSigned => VectorBin::AddClamped(Sign::Signed, tiny(lane)?),
            Int::AddUnsigned => VectorBin::AddClamped(Sign::Unsigned, tiny(lane)?),
            Int::SubSigned => VectorBin::SubClamped(Sign::Signed, tiny(lane)?),
            Int::SubUnsigned => VectorBin::SubClamped(Sign::Unsigned, tiny(lane)?),
            Int::Equal => VectorBin::Equal(lane),
            Int::Greater => VectorBin::Greater(lane),
            Int::MulLow if lane == Lane::W => VectorBin::MulWord,
            Int::MulLow if lane == Lane::D => VectorBin::MulDword,
            Int::MulHigh if lane == Lane::W => return Some(self.high_words(Sign::Signed, a, b)),
            Int::MulHighUnsigned if lane == Lane::W => return Some(self.high_words(Sign::Unsigned, a, b)),
            Int::MulLow | Int::MulHigh | Int::MulHighUnsigned => return None,
            Int::Average => VectorBin::Average(tiny(lane)?),
            Int::MinUnsigned => VectorBin::Min(Sign::Unsigned, short(lane)?),
            Int::MaxUnsigned => VectorBin::Max(Sign::Unsigned, short(lane)?),
            Int::MinSigned => VectorBin::Min(Sign::Signed, short(lane)?),
            Int::MaxSigned => VectorBin::Max(Sign::Signed, short(lane)?),
        };
        Some(self.lanewise(op, a, b))
    }

    /// 16 ビットの欄の積の上位 (PMULHW・PMULHUW)。
    pub(super) fn high_words(&mut self, sign: Sign, a: V128, b: V128) -> V128 {
        let low = self.lanewise(VectorBin::MulLong(sign, Half::Low, Short::W), a, b);
        let high = self.lanewise(VectorBin::MulLong(sign, Half::High, Short::W), a, b);
        self.vector(Packed::Shuffle([low, high], lanes(2, |at| at.wrapping_mul(2).wrapping_add(1))))
    }

    /// 欄をまたぐ整数の演算。
    ///
    /// # 契約
    /// - 拒む: SSE2 に無い幅の組なら `None`
    /// - 後: 参照実行器の演算と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn mix(&mut self, op: Mix, a: V128, b: V128) -> Option<V128> {
        Some(match op {
            Mix::UnpackLow(lane) => self.vector(Packed::Shuffle([a, b], unpack(lane, false))),
            Mix::UnpackHigh(lane) => self.vector(Packed::Shuffle([a, b], unpack(lane, true))),
            Mix::PackSigned(Lane::W) => self.lanewise(VectorBin::Narrow(Sign::Signed, Middle::W), a, b),
            Mix::PackSigned(Lane::D) => self.lanewise(VectorBin::Narrow(Sign::Signed, Middle::D), a, b),
            Mix::PackSigned(Lane::B | Lane::Q) => return None,
            Mix::PackUnsigned => self.lanewise(VectorBin::Narrow(Sign::Unsigned, Middle::W), a, b),
            Mix::MulWide => {
                // 偶数の 32 ビットの欄を下位の半分へ寄せてから、広い積を作る。
                let even = lanes(4, |at| at.wrapping_mul(2) & 3);
                let a = self.vector(Packed::Shuffle([a, a], even));
                let b = self.vector(Packed::Shuffle([b, b], even));
                self.lanewise(VectorBin::MulLong(Sign::Unsigned, Half::Low, Short::D), a, b)
            }
            Mix::MulAdd => self.lanewise(VectorBin::MulAdd, a, b),
            Mix::SumAbsDiff => {
                let most = self.lanewise(VectorBin::Max(Sign::Unsigned, Short::B), a, b);
                let least = self.lanewise(VectorBin::Min(Sign::Unsigned, Short::B), a, b);
                let apart = self.lanewise(VectorBin::Sub(Lane::B), most, least);
                let words = self.vector(Packed::Un(VectorUn::AddPairs(Sign::Unsigned, Tiny::B), apart));
                let dwords = self.vector(Packed::Un(VectorUn::AddPairs(Sign::Unsigned, Tiny::W), words));
                let by = self.b.c(32);
                let high = self.vector(Packed::Shift(Shift::Right, Lane::Q, dwords, by));
                let mask = self.vector(Packed::Const([0xFFFF_FFFF; 2]));
                let low = self.lanewise(VectorBin::And, dwords, mask);
                self.lanewise(VectorBin::Add(Lane::Q), low, high)
            }
        })
    }
}
