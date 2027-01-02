//! 整数の逆数の見積もり (URECPE・URSQRTE) と、符号を混ぜた飽和の足し算 (SUQADD・USQADD)。

use sake_isa::{Sign, Fraction};
use sake_arm64::bits::ones;
use sake_arm64::inst::{Lane, Shape};
use sake_cpu::inst::sse::Shift;
use crate::ir::V128;
use crate::ir::vector::{Packed, VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::width;

/// 見積もる答えのビット数。仮数の見積もりは 1023 より小さい。
const BITS: u32 = 10;

impl ArmExec<'_> {
    /// 32 ビットの要素ごとに、`cost(b)` が `limit` 以下の最大の `b` (1023 以下)。`cost` は `b` について増える。
    fn largest<F: Fn(&mut Self, V128) -> V128>(&mut self, limit: u64, cost: F) -> V128 {
        let limit = self.all(Lane::S, limit);
        let mut best = self.constant(0);
        for at in (0..BITS).rev() {
            let bit = self.all(Lane::S, 1u64.wrapping_shl(at));
            let tried = self.both(VectorBin::Or, best, bit);
            let spent = cost(self, tried);
            let over = self.over(Sign::Unsigned, Lane::S, spent, limit);
            best = self.packed(Packed::Pick(over, [best, tried]));
        }
        best
    }

    /// `quotient` を丸めて上へ寄せた仮数の見積もり。
    fn rounded(&mut self, quotient: V128) -> V128 {
        let one = self.all(Lane::S, 1);
        let value = self.both(VectorBin::Add(width(Lane::S)), quotient, one);
        self.right(Sign::Unsigned, Lane::S, value, 1, Fraction::Cut)
    }

    /// 仮数の見積もりを上位へ置き、引数 `scaled` が `least` より小さい要素は全て 1 にする。
    fn fixed_point(&mut self, estimate: V128, scaled: V128, least: u64) -> V128 {
        let value = self.moved(Shift::Left, Lane::S, estimate, 23);
        let least = self.all(Lane::S, least);
        let small = self.over(Sign::Unsigned, Lane::S, least, scaled);
        self.both(VectorBin::Or, value, small)
    }

    /// 32 ビットの要素ごとの、256 から 511 の `scaled` の逆数の見積もり: `2^19 / (2 scaled + 1)` を丸めた値。
    pub(crate) fn reciprocal_digits(&mut self, scaled: V128) -> V128 {
        let doubled = self.odd(scaled);
        let quotient = self.largest(1 << 19, |exec, b| exec.product(Lane::S, b, doubled));
        self.rounded(quotient)
    }

    /// 32 ビットの要素ごとの、128 から 511 の `scaled` の平方根の逆数の見積もり: `middle × b²` が `2^28` より小さい最大の `b` を丸めた値。
    pub(crate) fn root_digits(&mut self, scaled: V128) -> V128 {
        // 256 より小さければ 2 scaled + 1、他は 2 (scaled | 1)。
        let odd = self.odd(scaled);
        let one = self.all(Lane::S, 1);
        let two = self.all(Lane::S, 2);
        let even = self.both(VectorBin::Sub(width(Lane::S)), odd, one);
        let even = self.both(VectorBin::Or, even, two);
        let limit = self.all(Lane::S, 255);
        let high = self.over(Sign::Unsigned, Lane::S, scaled, limit);
        let middle = self.packed(Packed::Pick(high, [even, odd]));
        let root = self.largest(0x0FFF_FFFF, |exec, b| {
            let square = exec.product(Lane::S, b, b);
            exec.product(Lane::S, square, middle)
        });
        self.rounded(root)
    }

    /// 32 ビットの要素ごとの `2 scaled + 1`。
    fn odd(&mut self, scaled: V128) -> V128 {
        let one = self.all(Lane::S, 1);
        let twice = self.both(VectorBin::Add(width(Lane::S)), scaled, scaled);
        self.both(VectorBin::Or, twice, one)
    }

    /// URECPE: 0.5 より小さい要素は全て 1。
    pub(super) fn integer_reciprocal(&mut self, n: V128) -> V128 {
        let scaled = self.right(Sign::Unsigned, Lane::S, n, 23, Fraction::Cut);
        let estimate = self.reciprocal_digits(scaled);
        self.fixed_point(estimate, scaled, 256)
    }

    /// URSQRTE: 0.25 より小さい要素は全て 1。
    pub(super) fn integer_root(&mut self, n: V128) -> V128 {
        let scaled = self.right(Sign::Unsigned, Lane::S, n, 23, Fraction::Cut);
        let estimate = self.root_digits(scaled);
        self.fixed_point(estimate, scaled, 128)
    }

    /// 符号つきの `old` に符号なしの `n` を足す (`sign` が `Signed`) か、符号なしの `old` に符号つきの `n` を足して飽和する。
    pub(super) fn add_mixed(&mut self, sign: Sign, shape: Shape, old: V128, n: V128) -> V128 {
        let lane = shape.lane;
        let sum = self.both(VectorBin::Add(width(lane)), old, n);
        if sign.is_signed() {
            // 符号なしの値を足すので、溢れるのは上だけ。最大の値までの残り (符号なしで表せる) より多ければ溢れる。
            let most = self.all(lane, ones(lane.bits().wrapping_sub(1)));
            let room = self.both(VectorBin::Sub(width(lane)), most, old);
            let over = self.over(Sign::Unsigned, lane, n, room);
            self.raise(shape, over);
            return self.packed(Packed::Pick(over, [most, sum]));
        }
        // 正の値を足せば桁上がりで溢れ、負の値を足せばその大きさが old より大きいと 0 を下回る。
        let negative = self.right(Sign::Signed, lane, n, lane.bits().wrapping_sub(1), Fraction::Cut);
        let carried = self.over(Sign::Unsigned, lane, old, sum);
        let over = self.both(VectorBin::AndNot, carried, negative);
        let taken = self.each(VectorUn::Neg(width(lane)), n);
        let below = self.over(Sign::Unsigned, lane, taken, old);
        let under = self.both(VectorBin::And, below, negative);
        let clamped = self.both(VectorBin::Or, over, under);
        self.raise(shape, clamped);
        let full = self.both(VectorBin::Or, sum, over);
        self.both(VectorBin::AndNot, full, under)
    }
}
