//! 浮動小数の二項と三項の演算。

use sake_arm64::fp::Extreme;
use sake_arm64::inst::{FloatOp, Lane};
use sake_arm64::Vreg;
use sake_cpu::ieee::Size;
use crate::exact::fused::Fused;
use crate::exact::lossless::Lossless;
use crate::exact::{self, Extent, Floats};
use crate::ir::vector::{FloatBin, FloatUn, Order, Packed, VectorBin, VectorUn};
use crate::ir::{Bin, V128};
use crate::arm64::Effect;
use crate::arm64::exec::ArmExec;
use super::{Form, INEXACT, UNUSUAL, power_of_two};

impl ArmExec<'_> {
    /// FPCR が既定の丸めと非正規化数の扱いでなければ抜ける。ブロックの中で一度だけ確かめる (FPCR はブロックの中で変わらない)。
    pub(super) fn plain(&mut self) {
        if !self.settled.plain {
            self.settled.plain = true;
            let when = self.b.bin_c(Bin::And, self.now.control, UNUSUAL);
            self.b.effect(Effect::Leave { when });
        }
    }

    /// 不正確の印が仮定のとおりで、FPCR が既定の形 ([`ArmExec::plain`]) でなければ抜ける。FPSR を書くまで一度だけ確かめる。
    pub(super) fn steady(&mut self) {
        self.plain();
        if self.settled.rounding == exact::Rounding::Rounded && !self.settled.steady {
            self.settled.steady = true;
            let inexact = self.b.bin_c(Bin::And, self.now.status, INEXACT);
            let when = self.b.bin_c(Bin::Xor, inexact, INEXACT);
            self.b.effect(Effect::Leave { when });
        }
    }

    /// 計算に使う値: 最下位の欄だけを使うなら元の計算の値、下の半分だけの形なら、残りの欄にも同じ値を並べる。
    pub(super) fn source(&mut self, form: Form, value: V128) -> V128 {
        match form.extent {
            Extent::Low => self.lowest(form.size, value),
            Extent::All if form.shape.lane == Lane::S && form.shape.count == 2 => self.repeated(Lane::D, value, 0),
            Extent::All => value,
        }
    }

    /// どちらかの値の計算する欄に NaN があれば抜ける。
    #[flux_rs::spec(fn(&mut Self, Form, [V128; 2]))]
    pub(super) fn ordered(&mut self, form: Form, [a, b]: [V128; 2]) {
        let equal = VectorBin::Float(FloatBin::Compare(Order::Equal), form.size);
        let mut ok = self.both(equal, a, a);
        if b != a {
            let other = self.both(equal, b, b);
            ok = self.both(VectorBin::And, ok, other);
        }
        self.require(form.size, form.extent, ok);
    }

    /// 浮動小数点の符号を変えた値。
    pub(super) fn negated(&mut self, size: Size, value: V128) -> V128 {
        self.each(VectorUn::Float(FloatUn::Neg, size), value)
    }

    /// NaN でない二つの値の比較の覆い。
    #[flux_rs::spec(fn(&mut Self, Form, Order, [V128; 2]) -> V128)]
    pub(super) fn compared(&mut self, form: Form, order: Order, [a, b]: [V128; 2]) -> V128 {
        self.plain();
        self.ordered(form, [a, b]);
        self.both(VectorBin::Float(FloatBin::Compare(order), form.size), a, b)
    }

    /// 要素ごとの演算。`d` は書き込み先の元の値。
    ///
    /// # 契約
    /// - 後: `form` の欄が、参照実行器の binary と同じ値 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, FloatOp, Form, [V128; 3]) -> V128)]
    pub(super) fn float_binary(&mut self, op: FloatOp, form: Form, values: [V128; 3]) -> V128 {
        let Form { size, extent, .. } = form;
        let [d, n, m] = values.map(|value| self.source(form, value));
        let abs = VectorUn::Float(FloatUn::Abs, size);
        match op {
            FloatOp::Add => self.computed(FloatBin::Add, form, [n, m]),
            FloatOp::Sub => self.computed(FloatBin::Sub, form, [n, m]),
            // 0 と無限大の積だけが FMUL と違い、無限大は抜ける。
            FloatOp::Mul | FloatOp::MulExtended => self.computed(FloatBin::Mul, form, [n, m]),
            FloatOp::Div => self.computed(FloatBin::Div, form, [n, m]),
            FloatOp::Difference => {
                let value = self.computed(FloatBin::Sub, form, [n, m]);
                self.each(abs, value)
            }
            FloatOp::MulNegate => {
                let value = self.computed(FloatBin::Mul, form, [n, m]);
                self.negated(size, value)
            }
            FloatOp::Extreme(which) => self.float_extreme(which, form, [n, m]),
            FloatOp::MulAdd => {
                self.steady();
                self.fused(size, extent, d, [n, m])
            }
            FloatOp::MulSub => {
                self.steady();
                let n = self.negated(size, n);
                self.fused(size, extent, d, [n, m])
            }
            FloatOp::ReciprocalStep => self.step(form, 2, [n, m]),
            FloatOp::RootStep => {
                let value = self.step(form, 3, [n, m]);
                let half = self.every(size, power_of_two(size, -1));
                // 半分にするのは、結果が正規化数である限り正確。
                self.arithmetic(FloatBin::Mul, size, extent, [value, half])
            }
            FloatOp::Equal => self.compared(form, Order::Equal, [n, m]),
            FloatOp::Greater => self.compared(form, Order::Less, [m, n]),
            FloatOp::GreaterEqual => self.compared(form, Order::LessEqual, [m, n]),
            FloatOp::AbsGreater | FloatOp::AbsGreaterEqual => {
                let [n, m] = [n, m].map(|value| self.each(abs, value));
                self.compared(form, if op == FloatOp::AbsGreater { Order::Less } else { Order::LessEqual }, [m, n])
            }
        }
    }

    /// 和・差・積・商。
    #[flux_rs::spec(fn(&mut Self, FloatBin, Form, [V128; 2]) -> V128)]
    pub(super) fn computed(&mut self, op: FloatBin, form: Form, values: [V128; 2]) -> V128 {
        self.steady();
        let value = self.arithmetic(op, form.size, form.extent, values);
        self.kept(op, form.size, form.extent, values, value);
        value
    }

    /// 整数 `from` から積を引く、一度だけ丸める計算 (ニュートン法の一段)。
    #[flux_rs::spec(fn(&mut Self, Form, u8, [V128; 2]) -> V128)]
    pub(super) fn step(&mut self, form: Form, from: u8, [n, m]: [V128; 2]) -> V128 {
        self.steady();
        let from = match form.size {
            Size::Single => u64::from(f32::from(from).to_bits()),
            Size::Double => f64::from(from).to_bits(),
        };
        let from = self.every(form.size, from);
        let n = self.negated(form.size, n);
        self.fused(form.size, form.extent, from, [n, m])
    }

    /// 大きい方か小さい方。NaN は抜けるので、数を選ぶ形も同じになる。
    #[flux_rs::spec(fn(&mut Self, Extreme, Form, [V128; 2]) -> V128)]
    pub(super) fn float_extreme(&mut self, which: Extreme, form: Form, [n, m]: [V128; 2]) -> V128 {
        let equal = self.compared(form, Order::Equal, [n, m]);
        let (choice, zeros) = if which.largest { (FloatBin::Most, VectorBin::And) } else { (FloatBin::Least, VectorBin::Or) };
        let chosen = self.both(VectorBin::Float(choice, form.size), n, m);
        // 等しい値は、符号の違う 0 どうしの他はビットも同じ。
        let same = self.both(zeros, n, m);
        self.packed(Packed::Pick(equal, [same, chosen]))
    }

    /// 一度だけ丸める積和 `±ra ± rn × rm`。`negate` は、積と足す値の符号を変えるか。
    #[flux_rs::spec(fn(&mut Self, Form, [bool; 2], [Vreg; 3]) -> V128)]
    pub(super) fn fused_multiply(&mut self, form: Form, [negate_product, negate_addend]: [bool; 2], [rn, rm, ra]: [Vreg; 3]) -> V128 {
        self.steady();
        let [mut n, m, mut a] = [rn, rm, ra].map(|reg| {
            let value = self.v(reg);
            self.source(form, value)
        });
        if negate_product {
            n = self.negated(form.size, n);
        }
        if negate_addend {
            a = self.negated(form.size, a);
        }
        self.fused(form.size, form.extent, a, [n, m])
    }
}
