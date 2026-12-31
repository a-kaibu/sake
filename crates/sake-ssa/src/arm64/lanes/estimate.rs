//! 整数の逆数の見積もり (URECPE・URSQRTE) と、符号を混ぜた飽和の足し算 (SUQADD・USQADD)。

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
            let over = self.over(false, Lane::S, spent, limit);
            best = self.packed(Packed::Pick(over, [best, tried]));
        }
        best
    }

    /// 32 ビットの要素の上位の 9 ビット `scaled` と `2 scaled + 1`。
    fn argument(&mut self, n: V128) -> [V128; 2] {
        let scaled = self.right(false, Lane::S, n, 23, false);
        let one = self.all(Lane::S, 1);
        let twice = self.both(VectorBin::Add(width(Lane::S)), scaled, scaled);
        [scaled, self.both(VectorBin::Or, twice, one)]
    }

    /// 仮数の見積もり `estimate` を丸めて上へ寄せ、引数 `scaled` が `least` より小さい要素は全て 1 にする。
    fn estimated(&mut self, estimate: V128, scaled: V128, least: u64) -> V128 {
        let one = self.all(Lane::S, 1);
        let value = self.both(VectorBin::Add(width(Lane::S)), estimate, one);
        let value = self.right(false, Lane::S, value, 1, false);
        let value = self.moved(Shift::Left, Lane::S, value, 23);
        let least = self.all(Lane::S, least);
        let small = self.over(false, Lane::S, least, scaled);
        self.both(VectorBin::Or, value, small)
    }

    /// URECPE: `2^19 / (2 scaled + 1)` を丸めた値。0.5 より小さい要素は全て 1。
    pub(super) fn integer_reciprocal(&mut self, n: V128) -> V128 {
        let [scaled, doubled] = self.argument(n);
        let quotient = self.largest(1 << 19, |exec, b| exec.product(Lane::S, b, doubled));
        self.estimated(quotient, scaled, 256)
    }

    /// URSQRTE: `middle × b²` が `2^28` より小さい最大の `b` を丸めた値。0.25 より小さい要素は全て 1。
    pub(super) fn integer_root(&mut self, n: V128) -> V128 {
        let [scaled, odd] = self.argument(n);
        // 256 より小さければ 2 scaled + 1、他は 2 (scaled | 1)。
        let two = self.all(Lane::S, 2);
        let one = self.all(Lane::S, 1);
        let even = self.both(VectorBin::Sub(width(Lane::S)), odd, one);
        let even = self.both(VectorBin::Or, even, two);
        let limit = self.all(Lane::S, 255);
        let high = self.over(false, Lane::S, scaled, limit);
        let middle = self.packed(Packed::Pick(high, [even, odd]));
        let root = self.largest(0x0FFF_FFFF, |exec, b| {
            let square = exec.product(Lane::S, b, b);
            exec.product(Lane::S, square, middle)
        });
        self.estimated(root, scaled, 128)
    }

    /// 符号つきの `old` に符号なしの `n` を足す (`signed`) か、符号なしの `old` に符号つきの `n` を足して飽和する。
    pub(super) fn add_mixed(&mut self, signed: bool, shape: Shape, old: V128, n: V128) -> V128 {
        let lane = shape.lane;
        let sum = self.both(VectorBin::Add(width(lane)), old, n);
        if signed {
            // 符号なしの値を足すので、溢れるのは上だけ。最大の値までの残り (符号なしで表せる) より多ければ溢れる。
            let most = self.all(lane, ones(lane.bits().wrapping_sub(1)));
            let room = self.both(VectorBin::Sub(width(lane)), most, old);
            let over = self.over(false, lane, n, room);
            self.raise(shape, over);
            return self.packed(Packed::Pick(over, [most, sum]));
        }
        // 正の値を足せば桁上がりで溢れ、負の値を足せばその大きさが old より大きいと 0 を下回る。
        let negative = self.right(true, lane, n, lane.bits().wrapping_sub(1), false);
        let carried = self.over(false, lane, old, sum);
        let over = self.both(VectorBin::AndNot, carried, negative);
        let taken = self.each(VectorUn::Neg(width(lane)), n);
        let below = self.over(false, lane, taken, old);
        let under = self.both(VectorBin::And, below, negative);
        let clamped = self.both(VectorBin::Or, over, under);
        self.raise(shape, clamped);
        let full = self.both(VectorBin::Or, sum, over);
        self.both(VectorBin::AndNot, full, under)
    }
}
