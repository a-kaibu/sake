//! 浮動小数の 1 オペランドの演算と、例外の旗。

use sake_arm64::fp::Rounding;
use sake_arm64::inst::{FloatUnary, ZeroTest};
use sake_cpu::ieee::Size;
use sake_num::{Absent, OrAbsent as _};
use crate::exact::lossless::Lossless;
use crate::exact::Floats;
use crate::ir::vector::{Change, FloatUn, Half, Order, Packed, VectorUn};
use crate::ir::{Node, V128};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::sign;
use super::{Form};

impl ArmExec<'_> {
    /// 一つの要素だけで決まる演算。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない演算なら `None`
    /// - 後: `form` の欄が、参照実行器の unary と同じ値 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn float_unary(&mut self, op: FloatUnary, form: Form, n: V128) -> Option<V128> {
        let Form { size, extent, .. } = form;
        Some(match op {
            FloatUnary::Move => n,
            FloatUnary::Abs => self.each(VectorUn::Float(FloatUn::Abs, size), n),
            FloatUnary::Neg => self.negated(size, n),
            FloatUnary::Root => {
                self.steady();
                let n = self.source(form, n);
                let value = self.root(size, extent, n);
                self.kept_root(size, extent, n, value);
                value
            }
            FloatUnary::Round { rounding, exact } => {
                if exact {
                    self.steady();
                } else {
                    self.plain();
                }
                let n = self.source(form, n);
                self.ordered(form, [n, n]);
                let value = self.whole(size, rounding.absent(Absent::Omitted, Rounding::Nearest), n)?;
                if exact {
                    self.kept_whole(size, extent, n, value);
                }
                value
            }
            FloatUnary::Compare(test) => {
                let n = self.source(form, n);
                let zero = self.every(size, 0);
                let (order, values) = match test {
                    ZeroTest::Greater => (Order::Less, [zero, n]),
                    ZeroTest::GreaterEqual => (Order::LessEqual, [zero, n]),
                    ZeroTest::Equal => (Order::Equal, [n, zero]),
                    ZeroTest::LessEqual => (Order::LessEqual, [n, zero]),
                    ZeroTest::Less => (Order::Less, [n, zero]),
                };
                self.compared(form, order, values)
            }
            FloatUnary::ToFixed(to, rounding) => {
                let whole = self.fixed(form, n, to, rounding)?;
                match size {
                    Size::Single => self.each(VectorUn::Change(Change::ToInts(sign(to.signed), size)), whole),
                    Size::Double => self.by_word(form, whole, |exec, x| {
                        let value = exec.b.intern(Node::Packed(Packed::ToWord(sign(to.signed), size, x)));
                        exec.packed(Packed::Splat(sake_cpu::inst::sse::Lane::Q, value))
                    }),
                }
            }
            FloatUnary::FromFixed(from) => {
                self.steady();
                let signed = sign(from.signed);
                let n = self.source(form, n);
                let value = match size {
                    Size::Single => {
                        let value = self.each(VectorUn::Change(Change::FromInts(signed, size)), n);
                        self.kept_ints(signed, extent, n, value);
                        value
                    }
                    Size::Double => self.by_word(form, n, |exec, x| {
                        let int = exec.half(x, Half::Low);
                        let value = exec.packed(Packed::FromWord(signed, size, int));
                        exec.kept_word(signed, size, int, value);
                        value
                    }),
                };
                self.scaled(size, value, from.fraction.cast_signed().wrapping_neg())
            }
            FloatUnary::Reciprocal => self.float_reciprocal(form, n),
            FloatUnary::ReciprocalRoot => self.float_root_reciprocal(form, n),
            FloatUnary::ReciprocalExponent => self.float_exponent_reciprocal(form, n),
        })
    }

    /// 最下位の要素を比べた答えのフラグ。
    #[flux_rs::spec(fn(&mut Self, Form, [V128; 2]))]
    pub(super) fn float_flags(&mut self, form: Form, values: [V128; 2]) {
        let [n, m] = values.map(|value| self.source(form, value));
        self.plain();
        self.ordered(form, [n, m]);
        let [less, equal] = [Order::Less, Order::Equal].map(|order| self.b.intern(Node::Packed(Packed::Test(order, form.size, [n, m]))));
        self.now.flags.order(self.b, less, equal);
    }
}
