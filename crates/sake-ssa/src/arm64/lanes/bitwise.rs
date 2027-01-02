//! ビットの並びを要素ごとに調べる演算: 先頭のビットの数え上げと、繰り上がりのない積。

use sake_isa::{Sign, Fraction};
use sake_arm64::inst::Lane;
use sake_cpu::inst::sse::Shift;
use crate::ir::V128;
use crate::ir::vector::{VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;

impl ArmExec<'_> {
    /// 要素ごとの、上から続く 0 の数。
    ///
    /// 一番上の 1 より下を全て 1 にし、残った 0 をバイトごとに数えて、隣を足して要素の幅にする。
    pub(super) fn leading_zeros(&mut self, lane: Lane, mut value: V128) -> V128 {
        let mut by = 1;
        while by < lane.bits() {
            let lower = self.right(Sign::Unsigned, lane, value, by, Fraction::Cut);
            value = self.both(VectorBin::Or, value, lower);
            by = by.wrapping_shl(1);
        }
        let zeros = self.each(VectorUn::Not, value);
        let mut counts = self.each(VectorUn::CountOnes, zeros);
        let mut counted = Lane::B;
        while counted.bits() < lane.bits() {
            counts = self.pair_sums(Sign::Unsigned, counted, counts);
            counted = counted.doubled();
        }
        counts
    }

    /// 要素ごとの、符号のビットに続く同じビットの数。
    pub(super) fn leading_signs(&mut self, lane: Lane, value: V128) -> V128 {
        // 隣のビットとの違いは、符号のビットが必ず 0 で、続く同じビットの数だけ 0 が後に並ぶ。
        let shifted = self.right(Sign::Signed, lane, value, 1, Fraction::Cut);
        let changes = self.both(VectorBin::Xor, value, shifted);
        let zeros = self.leading_zeros(lane, changes);
        let one = self.all(lane, 1);
        self.both(VectorBin::Sub(crate::arm64::vector::width(lane)), zeros, one)
    }

    /// ビット `at` が立っている要素だけ全て 1 の値。
    pub(super) fn bit_mask(&mut self, lane: Lane, value: V128, at: u32) -> V128 {
        let top = lane.bits().wrapping_sub(1);
        let raised = self.moved(Shift::Left, lane, value, top.wrapping_sub(at));
        self.right(Sign::Signed, lane, raised, top, Fraction::Cut)
    }

    /// 要素ごとの繰り上がりのない積の、要素の幅の下位。
    /// 幅 `source` より上が 0 (`lane` と同じならそのまま) なので、積に寄与するビットだけ数える。
    ///
    /// # 契約
    /// - 前: `b` の `source` より上のビットは 0、`source` は `lane` 以下 @caller
    /// - 後: 要素ごとの繰り上がりのない積 @test(arm64_vector_bit_operations_match_the_reference)
    pub(super) fn carryless_product(&mut self, lane: Lane, source: Lane, a: V128, b: V128) -> V128 {
        let mut product = self.constant(0);
        for at in 0..source.bits() {
            let mask = self.bit_mask(lane, b, at);
            let moved = self.moved(Shift::Left, lane, a, at);
            let term = self.both(VectorBin::And, moved, mask);
            product = self.both(VectorBin::Xor, product, term);
        }
        product
    }
}
