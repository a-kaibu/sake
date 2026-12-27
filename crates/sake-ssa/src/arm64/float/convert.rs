//! 丸めと、整数や固定小数との変換。

use sake_arm64::fp::{Fixed, Rounding};
use sake_arm64::inst::Lane;
use sake_arm64::{Gpr, Size as Width, Vreg};
use sake_cpu::ieee::Size;
use crate::exact::lossless::{Lossless, magnitude};
use crate::exact::{Extent, Floats};
use crate::ir::vector::{FloatBin, FloatUn, Order, Packed, Toward, VectorBin, VectorUn};
use crate::ir::V128;
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::sign;
use super::{Form, power_of_two};

impl ArmExec<'_> {
    /// 整数の値へ丸めた値。
    pub(super) fn whole(&mut self, size: Size, rounding: Rounding, x: V128) -> Option<V128> {
        let toward = match rounding {
            Rounding::Nearest => Toward::Nearest,
            Rounding::Up => Toward::Up,
            Rounding::Down => Toward::Down,
            Rounding::Zero | Rounding::Away => Toward::Zero,
            Rounding::Odd => return None,
        };
        let cut = self.each(VectorUn::Float(FloatUn::Round(toward), size), x);
        if rounding != Rounding::Away {
            return Some(cut);
        }
        // 切り捨てた分 (正確に求まる) の絶対値が 0.5 以上なら、0 から遠い隣。
        let lost = self.both(VectorBin::Float(FloatBin::Sub, size), x, cut);
        let lost = self.each(VectorUn::Float(FloatUn::Abs, size), lost);
        let (half, one) = (self.every(size, power_of_two(size, -1)), self.every(size, power_of_two(size, 0)));
        let far = self.both(VectorBin::Float(FloatBin::Compare(Order::LessEqual), size), half, lost);
        let magnitude = self.each(VectorUn::Float(FloatUn::Abs, size), x);
        let signs = self.both(VectorBin::Xor, x, magnitude);
        let one = self.both(VectorBin::Or, one, signs);
        let next = self.both(VectorBin::Float(FloatBin::Add, size), cut, one);
        Some(self.packed(Packed::Pick(far, [next, cut])))
    }

    /// 2 の `power` 乗を掛けた値。
    #[flux_rs::spec(fn(&mut Self, Size, V128, i32) -> V128)]
    pub(super) fn scaled(&mut self, size: Size, x: V128, power: i32) -> V128 {
        if power == 0 {
            return x;
        }
        let by = self.every(size, power_of_two(size, power));
        self.both(VectorBin::Float(FloatBin::Mul, size), x, by)
    }

    /// 固定小数点 `to` の整数へ丸めた、浮動小数点のままの値。
    pub(super) fn fixed(&mut self, form: Form, x: V128, to: Fixed, rounding: Rounding) -> Option<V128> {
        self.steady();
        let x = self.source(form, x);
        let x = self.scaled(form.size, x, to.fraction.cast_signed());
        let whole = self.whole(form.size, rounding, x)?;
        let signed = sign(to.signed);
        self.require_range(form.size, form.extent, whole, signed, magnitude(signed, to.size.bits()));
        self.kept_whole(form.size, form.extent, x, whole);
        Some(whole)
    }

    /// 倍精度の欄ごとに、一語を通す計算をする。
    pub(super) fn by_word<F: FnMut(&mut Self, V128) -> V128>(&mut self, form: Form, x: V128, mut by: F) -> V128 {
        let low = by(self, x);
        if form.extent == Extent::Low {
            return low;
        }
        let upper = self.repeated(Lane::D, x, 1);
        let high = by(self, upper);
        self.arranged(Lane::D, [low, high], |at| at.wrapping_mul(2))
    }

    /// 汎用レジスタの整数か固定小数点から変える。
    pub(super) fn integer_to_float(&mut self, form: Form, from: Fixed, rd: Vreg, rn: Gpr) {
        let int = self.part(from.size, rn);
        let int = if from.signed { self.signed(from.size, int) } else { int };
        let value = self.packed(Packed::FromWord(sign(from.signed), form.size, int));
        // 32 ビットの整数は、倍精度でいつも正確。
        if (form.size, from.size) != (Size::Double, Width::W) {
            self.steady();
            self.kept_word(sign(from.signed), form.size, int, value);
        }
        let value = self.scaled(form.size, value, from.fraction.cast_signed().wrapping_neg());
        self.finish(form.shape, rd, value);
    }
}
