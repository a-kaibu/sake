//! 半精度と単精度・倍精度の間の変換 (FCVT・FCVTL・FCVTN)。
//!
//! 欄のビットから直に求める。広げる向きは、信号を出す NaN でなければ正確で印に関わらない。狭める向きは、答えが半精度の正規化数になる
//! 入力は最も近い値へ丸め、非正規化数・0・無限大は正確なときに求める。他は命令の前で抜ける。

use sake_isa::{Sign, Fraction};
use sake_arm64::Vreg;
use sake_arm64::bits::ones;
use sake_arm64::inst::{Lane, Shape};
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Shift;

use crate::exact::Floats;
use crate::exact::lossless::Lossless;
use crate::arm64::Effect;
use crate::ir::Bin;
use crate::ir::vector::{Change, FloatBin, FloatUn, Order, Packed, Toward, VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::{small, width};
use super::estimate::layout;
use super::{Form, power_of_two};

/// 半精度の仮数の欄のビット数と指数のバイアス。
const FRACTION: u32 = 10;
const BIAS: u64 = 15;
/// FPCR の、NaN の答えを決まった値にする印 (DN)。
const DEFAULT_NAN: u64 = 0x0200_0000;

impl ArmExec<'_> {
    /// 半精度の `count` 個の要素 (`high` なら上の半分) を単精度か倍精度へ広げて `rd` に書く。信号を出す NaN か、FPCR の DN が
    /// 立っていれば抜ける。
    pub(super) fn widen_half(&mut self, form: Form, high: bool, rd: Vreg, rn: Vreg) {
        self.plain();
        let when = self.b.bin_c(Bin::And, self.now.control, DEFAULT_NAN);
        self.b.effect(Effect::Leave { when });
        let n = self.v(rn);
        let zero = self.all(Lane::H, 0);
        let offset = if high { 4 } else { 0 };
        let lane = form.shape.lane;
        let (fraction, bias) = layout(form.size);
        // 答えの欄ごとに、最下位の 16 ビットへ半精度の値、他へ 0。
        let step = small(lane.bits().wrapping_div(16));
        let half = self.arranged(Lane::H, [n, zero], |at| match (at.checked_div(step), at.checked_rem(step)) {
            (Some(element), Some(0)) => element.wrapping_add(offset),
            _ => 8,
        });
        let kept = self.all(lane, 0x7FFF);
        let magnitude = self.both(VectorBin::And, half, kept);
        // 信号を出す NaN は、指数の欄が全て 1 で、仮数の最上位が 0 の 0 でない値。
        let infinity = 0x1Fu64 << FRACTION;
        let first = self.all(lane, infinity.wrapping_add(1));
        let past = self.both(VectorBin::Sub(width(lane)), magnitude, first);
        let span = self.all(lane, ones(FRACTION.wrapping_sub(1)).wrapping_sub(1));
        let ok = self.over(Sign::Unsigned, lane, past, span);
        self.require(form.size, form.extent, ok);
        let sign = self.all(lane, 0x8000);
        let sign = self.both(VectorBin::And, half, sign);
        let sign = self.moved(Shift::Left, lane, sign, lane.bits().wrapping_sub(16));
        let shifted = self.moved(Shift::Left, lane, magnitude, fraction.wrapping_sub(FRACTION));
        let rebias = self.all(lane, bias.wrapping_sub(BIAS).wrapping_shl(fraction));
        let normal = self.both(VectorBin::Add(width(lane)), shifted, rebias);
        // 無限大と静かな NaN は、指数の欄を全て 1 にする (仮数は上へ詰めたまま)。
        let exponent = self.all(lane, bias.wrapping_mul(2).wrapping_add(1).wrapping_shl(fraction));
        let special = self.both(VectorBin::Or, shifted, exponent);
        let largest = self.all(lane, infinity.wrapping_sub(1));
        let is_special = self.over(Sign::Unsigned, lane, magnitude, largest);
        let value = self.packed(Packed::Pick(is_special, [special, normal]));
        // 非正規化数と 0 は、仮数の欄の整数の 2^-24 倍。単精度で求めて、倍精度ならそれを広げる。
        let whole = self.each(VectorUn::Change(Change::FromInts(Sign::Signed, Size::Single)), magnitude);
        let unit = self.every(Size::Single, power_of_two(Size::Single, -24));
        let denormal = self.both(VectorBin::Float(FloatBin::Mul, Size::Single), whole, unit);
        let least = self.all(lane, 1u64 << FRACTION);
        let is_denormal = self.over(Sign::Unsigned, lane, least, magnitude);
        let denormal = match form.size {
            Size::Single => denormal,
            Size::Double => {
                // 正規化数の欄の値は広げる前に 0 にして、広げる値をいつも読める値にする。
                let denormal = self.both(VectorBin::And, denormal, is_denormal);
                self.promoted(form.extent, denormal)
            }
        };
        let value = self.packed(Packed::Pick(is_denormal, [denormal, value]));
        let value = self.both(VectorBin::Or, value, sign);
        self.finish(form.shape, rd, value);
    }

    /// 単精度か倍精度の `form` の要素を半精度へ狭めて `rd` (`high` なら上の半分) に書く。
    pub(super) fn narrow_half(&mut self, form: Form, high: bool, rd: Vreg, rn: Vreg) {
        self.steady();
        let n = self.v(rn);
        let n = self.source(form, n);
        let lane = form.shape.lane;
        let (fraction, bias) = layout(form.size);
        let dropped = fraction.wrapping_sub(FRACTION);
        let top = 1u64.wrapping_shl(lane.bits().wrapping_sub(1));
        let sign = self.all(lane, top);
        let magnitude = self.both(VectorBin::AndNot, n, sign);
        let one = self.all(lane, 1);
        // 半精度の最小の正規化数から、無限大へ丸まる 65520 の手前までが正規化数の答え。
        let least = bias.wrapping_sub(BIAS).wrapping_add(1).wrapping_shl(fraction);
        let limit = bias.wrapping_add(BIAS).wrapping_shl(fraction) | ones(11).wrapping_shl(fraction.wrapping_sub(11));
        let lowest = self.all(lane, least);
        let tiny = self.over(Sign::Unsigned, lane, lowest, magnitude);
        let limit = self.all(lane, limit);
        let below_limit = self.over(Sign::Unsigned, lane, limit, magnitude);
        let mut normal = self.both(VectorBin::AndNot, below_limit, tiny);
        if self.unrounded() {
            let kept = self.all(lane, ones(dropped));
            let lost = self.both(VectorBin::And, magnitude, kept);
            let whole = self.over(Sign::Unsigned, lane, one, lost);
            normal = self.both(VectorBin::And, normal, whole);
        }
        // 非正規化数と 0 は、2^24 倍が整数なら正確で、印を立てない。整数の値は、2^fraction を足すと仮数の下位に現れる。
        let by = self.every(form.size, power_of_two(form.size, 24));
        let scaled = self.both(VectorBin::Float(FloatBin::Mul, form.size), magnitude, by);
        let cut = self.each(VectorUn::Float(FloatUn::Round(Toward::Zero), form.size), scaled);
        let exact = self.both(VectorBin::Float(FloatBin::Compare(Order::Equal), form.size), cut, scaled);
        let exact = self.both(VectorBin::And, exact, tiny);
        let shift = self.every(form.size, power_of_two(form.size, fraction.cast_signed()));
        let denormal = self.both(VectorBin::Float(FloatBin::Add, form.size), cut, shift);
        let low = self.all(lane, ones(FRACTION));
        let denormal = self.both(VectorBin::And, denormal, low);
        // 無限大は半精度の無限大。
        let infinity = self.all(lane, bias.wrapping_mul(2).wrapping_add(1).wrapping_shl(fraction));
        let differs = self.differs(lane, magnitude, infinity);
        let every = self.all(lane, ones(lane.bits()));
        let infinite = self.both(VectorBin::Xor, differs, every);
        let ok = self.both(VectorBin::Or, normal, exact);
        let ok = self.both(VectorBin::Or, ok, infinite);
        self.require(form.size, form.extent, ok);
        // 偶数への丸め: 落とす桁の半分より 1 小さい値に、残る最下位のビットを足してから切り捨てる。
        let rebias = self.all(lane, bias.wrapping_sub(BIAS).wrapping_shl(fraction));
        let rebiased = self.both(VectorBin::Sub(width(lane)), magnitude, rebias);
        let below = self.all(lane, ones(dropped.wrapping_sub(1)));
        let raised = self.both(VectorBin::Add(width(lane)), rebiased, below);
        let last = self.right(Sign::Unsigned, lane, magnitude, dropped, Fraction::Cut);
        let last = self.both(VectorBin::And, last, one);
        let raised = self.both(VectorBin::Add(width(lane)), raised, last);
        let rounded = self.right(Sign::Unsigned, lane, raised, dropped, Fraction::Cut);
        let rounded = self.packed(Packed::Pick(tiny, [denormal, rounded]));
        let largest = self.all(lane, 0x7C00);
        let rounded = self.packed(Packed::Pick(infinite, [largest, rounded]));
        let signs = self.right(Sign::Unsigned, lane, n, lane.bits().wrapping_sub(16), Fraction::Cut);
        let kept = self.all(lane, 0x8000);
        let signs = self.both(VectorBin::And, signs, kept);
        let half = self.both(VectorBin::Or, rounded, signs);
        let (count, step) = (small(form.shape.count), small(lane.bits().wrapping_div(16)));
        let nothing = self.all(Lane::H, 0);
        let gathered = self.arranged(Lane::H, [half, nothing], |at| if at < count { at.wrapping_mul(step) } else { 8 });
        self.set_narrow(Shape { lane: Lane::H, count: form.shape.count }, high, rd, gathered);
    }
}
