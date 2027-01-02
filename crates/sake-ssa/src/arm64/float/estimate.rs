//! 逆数・平方根の逆数・逆数の指数の見積もり (FRECPE・FRSQRTE・FRECPX)。
//!
//! 欄のビットから直に求める。答えが印を立てずに正規化数になる入力でなければ、命令の前で抜ける。

use sake_isa::{Sign, Fraction};
use sake_arm64::bits::ones;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Shift;

use crate::exact::Floats;
use crate::ir::V128;
use crate::ir::vector::{Packed, VectorBin};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::width;
use super::Form;

/// 形式の仮数の欄のビット数と指数のバイアス。
pub(super) const fn layout(size: Size) -> (u32, u64) {
    match size {
        Size::Single => (23, 127),
        Size::Double => (52, 1023),
    }
}

impl ArmExec<'_> {
    /// 欄の中の指数の欄の値 (符号のビットも上に残る)。
    fn upper(&mut self, form: Form, n: V128) -> V128 {
        self.right(Sign::Unsigned, form.shape.lane, n, layout(form.size).0, Fraction::Cut)
    }

    /// 欄の値が `from` から `to` まで (符号なし) でなければ抜ける。
    pub(super) fn require_between(&mut self, form: Form, value: V128, [from, to]: [u64; 2]) {
        let lane = form.shape.lane;
        let from_each = self.all(lane, from);
        let offset = self.both(VectorBin::Sub(width(lane)), value, from_each);
        let span = self.all(lane, to.wrapping_sub(from));
        let over = self.over(Sign::Unsigned, lane, offset, span);
        let every = self.all(lane, ones(lane.bits()));
        let ok = self.both(VectorBin::Xor, over, every);
        self.require(form.size, form.extent, ok);
    }

    /// 仮数の欄の上位 `bits` ビット。
    fn leading(&mut self, form: Form, n: V128, bits: u32) -> V128 {
        let lane = form.shape.lane;
        let shifted = self.right(Sign::Unsigned, lane, n, layout(form.size).0.wrapping_sub(bits), Fraction::Cut);
        let kept = self.all(lane, ones(bits));
        self.both(VectorBin::And, shifted, kept)
    }

    /// 指数の欄 `exponent` と 8 ビットの仮数の見積もり `digits` (下位の 32 ビットにある) を欄の形へ組む。
    fn assembled(&mut self, form: Form, exponent: V128, digits: V128) -> V128 {
        let (lane, (fraction, _)) = (form.shape.lane, layout(form.size));
        let kept = self.all(lane, 0xFF);
        let digits = self.both(VectorBin::And, digits, kept);
        let digits = self.moved(Shift::Left, lane, digits, fraction.wrapping_sub(8));
        let exponent = self.moved(Shift::Left, lane, exponent, fraction);
        self.both(VectorBin::Or, exponent, digits)
    }

    /// FRECPE: 指数の欄が 1 から `2 bias - 2` の値 (答えが正規化数) の見積もり。他は抜ける。
    pub(super) fn float_reciprocal(&mut self, form: Form, n: V128) -> V128 {
        self.plain();
        let n = self.source(form, n);
        let (lane, (_, bias)) = (form.shape.lane, layout(form.size));
        let upper = self.upper(form, n);
        let top = self.all(lane, bias.wrapping_mul(2).wrapping_add(1));
        let exponent = self.both(VectorBin::And, upper, top);
        let twice = bias.wrapping_mul(2);
        self.require_between(form, exponent, [1, twice.wrapping_sub(2)]);
        let leading = self.leading(form, n, 8);
        let half = self.all(lane, 256);
        let scaled = self.both(VectorBin::Or, leading, half);
        let digits = self.reciprocal_digits(scaled);
        let base = self.all(lane, twice.wrapping_sub(1));
        let answered = self.both(VectorBin::Sub(width(lane)), base, exponent);
        let magnitude = self.assembled(form, answered, digits);
        let sign = self.all(lane, 1u64.wrapping_shl(lane.bits().wrapping_sub(1)));
        let sign = self.both(VectorBin::And, n, sign);
        self.both(VectorBin::Or, sign, magnitude)
    }

    /// FRSQRTE: 正の正規化数の見積もり。他は抜ける。
    pub(super) fn float_root_reciprocal(&mut self, form: Form, n: V128) -> V128 {
        self.plain();
        let n = self.source(form, n);
        let (lane, (_, bias)) = (form.shape.lane, layout(form.size));
        // 符号のビットを含めた上の欄が 1 から「指数の欄の最大 - 1」なら、正の正規化数。
        let exponent = self.upper(form, n);
        self.require_between(form, exponent, [1, bias.wrapping_mul(2)]);
        let one = self.all(lane, 1);
        let parity = self.both(VectorBin::And, exponent, one);
        let zero = self.all(lane, 0);
        let odd = self.over(Sign::Unsigned, lane, parity, zero);
        // 指数の欄が偶数なら 256 | 仮数の上位 8 ビット、奇数なら 128 | 上位 7 ビット。
        let [wide, narrow] = [(8, 256), (7, 128)].map(|(bits, high)| {
            let leading = self.leading(form, n, bits);
            let high = self.all(lane, high);
            self.both(VectorBin::Or, leading, high)
        });
        let scaled = self.packed(Packed::Pick(odd, [narrow, wide]));
        let digits = self.root_digits(scaled);
        let base = self.all(lane, bias.wrapping_mul(3).wrapping_sub(1));
        let answered = self.both(VectorBin::Sub(width(lane)), base, exponent);
        let answered = self.right(Sign::Unsigned, lane, answered, 1, Fraction::Cut);
        self.assembled(form, answered, digits)
    }

    /// FRECPX: 指数の欄を反転し、仮数を 0 にする。指数の欄が 0 なら有限の最大の指数。NaN なら抜ける。
    pub(super) fn float_exponent_reciprocal(&mut self, form: Form, n: V128) -> V128 {
        let n = self.source(form, n);
        let (lane, (fraction, bias)) = (form.shape.lane, layout(form.size));
        let top = bias.wrapping_mul(2).wrapping_add(1);
        let sign = self.all(lane, 1u64.wrapping_shl(lane.bits().wrapping_sub(1)));
        let magnitude = self.both(VectorBin::AndNot, n, sign);
        self.require_between(form, magnitude, [0, top.wrapping_shl(fraction)]);
        let shifted = self.upper(form, magnitude);
        let zero = self.all(lane, 0);
        let normal = self.over(Sign::Unsigned, lane, shifted, zero);
        let all = self.all(lane, top);
        let inverted = self.both(VectorBin::Xor, shifted, all);
        let largest = self.all(lane, top.wrapping_sub(1));
        let exponent = self.packed(Packed::Pick(normal, [inverted, largest]));
        let exponent = self.moved(Shift::Left, lane, exponent, fraction);
        let signs = self.both(VectorBin::And, n, sign);
        self.both(VectorBin::Or, signs, exponent)
    }
}
