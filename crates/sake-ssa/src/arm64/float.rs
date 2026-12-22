//! 浮動小数点の命令の持ち上げ。
//!
//! FPSR の印を変えない計算だけを、Wasm の SIMD の演算で行う ([`Floats`])。丸めが最も近い値で非正規化数をそのまま計算する FPCR でないか、
//! 不正確の印 (IXC) が立っているという仮定が外れていれば、命令の前で抜ける ([`ArmExec::plain`]・[`ArmExec::steady`])。立っていない
//! という仮定 ([`crate::Rounding::Exact`]) では、誤差のある計算の前で抜ける ([`Lossless`])。NaN は、NaN の答えと無効の印の
//! 決まりが CPU ごとに違うので、入力でも結果でも抜ける。比較・最大・最小と正確な変換は、NaN でなければ印に関わらない。
//! 半精度の計算と、表で決まる見積もりの命令 (FRECPE・FRSQRTE など)、奇数へ丸める FCVTXN は持ち上げない。

use sake_arm64::fp::{Extreme, Fixed, Precision, Rounding};
use sake_arm64::inst::{Float, FloatOp, FloatUnary, Lane, Shape, ZeroTest};
use sake_arm64::{Gpr, Size as Width, Vreg};
use sake_cpu::ieee::Size;

use crate::exact::fused::Fused;
use crate::exact::lossless::{Lossless, magnitude};
use crate::exact::{self, Extent, Floats, Settled};
use crate::ir::vector::{Change, FloatBin, FloatUn, Half, Order, Packed, Toward, VectorBin, VectorUn};
use crate::ir::{Bin, Node, V128, Value};

use super::Effect;
use super::exec::ArmExec;
use super::vector::{sign, small};

/// FPCR の、既定では 0 の欄: 丸めの向き (22・23) と、非正規化数を 0 にする印 (24)。
const UNUSUAL: u64 = 0x01C0_0000;
/// FPSR の不正確の印 (IXC)。
const INEXACT: u64 = 0x10;

impl Floats for ArmExec<'_> {
    const DENORMALS_SIGNAL: bool = false;

    fn packed(&mut self, op: Packed) -> Value {
        self.b.push(Node::Packed(op))
    }

    fn made(&self, value: V128) -> Option<Packed> {
        self.b.packed(value.0)
    }

    ///
    /// 篩型で絞らない: 覆いはどの値でも
    #[flux_rs::spec(fn(&mut Self, Value, u64) -> ())]
    fn leave_unless(&mut self, mask: Value, cover: u64) {
        self.b.leave_unless(mask, cover, |when| Effect::Leave { when });
    }

    fn settled(&mut self) -> &mut Settled {
        self.settled
    }
}

/// 計算する形式の大きさ。
///
/// # 契約
/// - 拒む: 半精度なら `None`
/// - 後: 同じビット数の大きさ
const fn size_of(precision: Precision) -> Option<Size> {
    match precision {
        Precision::Half => None,
        Precision::Single => Some(Size::Single),
        Precision::Double => Some(Size::Double),
    }
}

/// 持ち上げる命令か。
///
/// # 契約
/// - 後: [`ArmExec::float`] が拒まない命令なら真 @test(the_arm64_reach_is_where_the_lifter_ends)
#[must_use]
pub(super) const fn lifted(inst: Float) -> bool {
    match inst {
        Float::Select { .. } => true,
        Float::Unary { op, precision, .. } => match op {
            FloatUnary::Move | FloatUnary::Abs | FloatUnary::Neg => true,
            FloatUnary::Reciprocal | FloatUnary::ReciprocalRoot | FloatUnary::ReciprocalExponent => false,
            FloatUnary::Root | FloatUnary::Round { .. } | FloatUnary::Compare(_) | FloatUnary::ToFixed(..) | FloatUnary::FromFixed(_) => size_of(precision).is_some(),
        },
        Float::Convert { from, to, rounding, .. } => size_of(from).is_some() && size_of(to).is_some() && rounding.is_none(),
        Float::Lanes { precision, .. }
        | Float::Pairs { precision, .. }
        | Float::Across { precision, .. }
        | Float::Fused { precision, .. }
        | Float::Compare { precision, .. }
        | Float::ConditionalCompare { precision, .. }
        | Float::ToGpr { precision, .. }
        | Float::FromGpr { precision, .. } => size_of(precision).is_some(),
    }
}

/// 2 の `power` 乗のビット。
///
/// # 契約
/// - 前: 結果は正規化数 @caller
/// - 後: 大きさ `size` の 2^power
///
/// 篩型で絞らない: ビットの並びを作るだけ
#[flux_rs::spec(fn(Size, i32) -> u64)]
const fn power_of_two(size: Size, power: i32) -> u64 {
    let (bias, fraction) = match size {
        Size::Single => (127i32, 23),
        Size::Double => (1023, 52),
    };
    let [low, high, ..] = bias.wrapping_add(power).to_le_bytes();
    u64::from_le_bytes([low, high, 0, 0, 0, 0, 0, 0]).wrapping_shl(fraction)
}

/// 計算の形: 大きさ、要素の並び、計算する欄。
#[derive(Clone, Copy)]
struct Form {
    size: Size,
    shape: Shape,
    extent: Extent,
}

impl Form {
    /// 形式 `precision` の `count` 個の要素の形。
    ///
    /// # 契約
    /// - 拒む: 半精度なら `None`
    /// - 後: 一つなら最下位の欄、他は全ての欄の形
    ///
    /// 篩型で絞らない: 数は解読の表の値
    #[flux_rs::spec(fn(Precision, u32) -> Option<Self>)]
    fn new(precision: Precision, count: u32) -> Option<Form> {
        let shape = Shape { lane: Lane::of(precision), count };
        size_of(precision).map(|size| Form { size, shape, extent: if count == 1 { Extent::Low } else { Extent::All } })
    }
}

impl ArmExec<'_> {
    /// FPCR が既定の丸めと非正規化数の扱いでなければ抜ける。ブロックの中で一度だけ確かめる (FPCR はブロックの中で変わらない)。
    ///
    /// # 契約
    /// - 後: まだ確かめていなければ、[`UNUSUAL`] の欄のどれかが立つときに抜ける作用
    /// - 変える: self.b, self.settled
    fn plain(&mut self) {
        if !self.settled.plain {
            self.settled.plain = true;
            let when = self.b.bin_c(Bin::And, self.now.control, UNUSUAL);
            self.b.effect(Effect::Leave { when });
        }
    }

    /// 不正確の印が仮定のとおりで、FPCR が既定の形 ([`ArmExec::plain`]) でなければ抜ける。FPSR を書くまで一度だけ確かめる。
    ///
    /// # 契約
    /// - 後: まだ確かめていなければ、IXC が 0 のときに抜ける作用。誤差の無い計算だけを残す持ち上げでは、IXC は見ない
    /// - 変える: self
    fn steady(&mut self) {
        self.plain();
        if self.settled.rounding == exact::Rounding::Rounded && !self.settled.steady {
            self.settled.steady = true;
            let inexact = self.b.bin_c(Bin::And, self.now.status, INEXACT);
            let when = self.b.bin_c(Bin::Xor, inexact, INEXACT);
            self.b.effect(Effect::Leave { when });
        }
    }

    /// 計算に使う値: 最下位の欄だけを使うなら元の計算の値、下の半分だけの形なら、残りの欄にも同じ値を並べる。
    ///
    /// # 契約
    /// - 後: 形の要素が `value` と同じで、計算する他の欄には形の要素だけがある値
    /// - 変える: self.b
    fn source(&mut self, form: Form, value: V128) -> V128 {
        match form.extent {
            Extent::Low => self.lowest(form.size, value),
            Extent::All if form.shape.lane == Lane::S && form.shape.count == 2 => self.repeated(Lane::D, value, 0),
            Extent::All => value,
        }
    }

    /// どちらかの値の計算する欄に NaN があれば抜ける。
    ///
    /// # 契約
    /// - 後: `form` の欄の一つでも NaN なら抜ける作用
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Form, [V128; 2]))]
    fn ordered(&mut self, form: Form, [a, b]: [V128; 2]) {
        let equal = VectorBin::Float(FloatBin::Compare(Order::Equal), form.size);
        let mut ok = self.both(equal, a, a);
        if b != a {
            let other = self.both(equal, b, b);
            ok = self.both(VectorBin::And, ok, other);
        }
        self.require(form.size, form.extent, ok);
    }

    /// 浮動小数点の符号を変えた値。
    ///
    /// # 契約
    /// - 後: 全ての欄の符号のビットを反した値
    /// - 変える: self.b
    fn negated(&mut self, size: Size, value: V128) -> V128 {
        self.each(VectorUn::Float(FloatUn::Neg, size), value)
    }

    /// NaN でない二つの値の比較の覆い。
    ///
    /// # 契約
    /// - 後: `a order b` が成り立つ欄が全て 1、他は 0 の値。NaN があれば抜ける作用を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Form, Order, [V128; 2]) -> V128)]
    fn compared(&mut self, form: Form, order: Order, [a, b]: [V128; 2]) -> V128 {
        self.plain();
        self.ordered(form, [a, b]);
        self.both(VectorBin::Float(FloatBin::Compare(order), form.size), a, b)
    }

    /// 要素ごとの演算。`d` は書き込み先の元の値。
    ///
    /// # 契約
    /// - 後: `form` の欄が、参照実行器の binary と同じ値 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, FloatOp, Form, [V128; 3]) -> V128)]
    fn float_binary(&mut self, op: FloatOp, form: Form, values: [V128; 3]) -> V128 {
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
    ///
    /// # 契約
    /// - 後: FPCR と FPSR を確かめてからの [`Floats::arithmetic`] と [`Lossless::kept`]
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, FloatBin, Form, [V128; 2]) -> V128)]
    fn computed(&mut self, op: FloatBin, form: Form, values: [V128; 2]) -> V128 {
        self.steady();
        let value = self.arithmetic(op, form.size, form.extent, values);
        self.kept(op, form.size, form.extent, values, value);
        value
    }

    /// 整数 `from` から積を引く、一度だけ丸める計算 (ニュートン法の一段)。
    ///
    /// # 契約
    /// - 前: `from` は 2 か 3 @caller
    /// - 後: `from - n × m`
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Form, u8, [V128; 2]) -> V128)]
    fn step(&mut self, form: Form, from: u8, [n, m]: [V128; 2]) -> V128 {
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
    ///
    /// # 契約
    /// - 後: 選んだ値。+0 は -0 より大きい
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Extreme, Form, [V128; 2]) -> V128)]
    fn float_extreme(&mut self, which: Extreme, form: Form, [n, m]: [V128; 2]) -> V128 {
        let equal = self.compared(form, Order::Equal, [n, m]);
        let (choice, zeros) = if which.largest { (FloatBin::Most, VectorBin::And) } else { (FloatBin::Least, VectorBin::Or) };
        let chosen = self.both(VectorBin::Float(choice, form.size), n, m);
        // 等しい値は、符号の違う 0 どうしの他はビットも同じ。
        let same = self.both(zeros, n, m);
        self.packed(Packed::Pick(equal, [same, chosen]))
    }

    /// 整数の値へ丸めた値。
    ///
    /// # 契約
    /// - 拒む: 奇数への丸めなら `None`
    /// - 後: 全ての欄を `rounding` の向きへ丸めた値 (NaN の欄は意味の無い値)
    /// - 変える: self
    fn whole(&mut self, size: Size, rounding: Rounding, x: V128) -> Option<V128> {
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
    ///
    /// # 契約
    /// - 前: 積は正確か、上に溢れる @caller
    /// - 後: `power` が 0 なら `x`、他は積
    /// - 変える: self
    ///
    /// 篩型で絞らない: 指数は -64 から 64 (解読の表の値)
    #[flux_rs::spec(fn(&mut Self, Size, V128, i32) -> V128)]
    fn scaled(&mut self, size: Size, x: V128, power: i32) -> V128 {
        if power == 0 {
            return x;
        }
        let by = self.every(size, power_of_two(size, power));
        self.both(VectorBin::Float(FloatBin::Mul, size), x, by)
    }

    /// 固定小数点 `to` の整数へ丸めた、浮動小数点のままの値。
    ///
    /// # 契約
    /// - 拒む: 奇数への丸めなら `None`
    /// - 後: 丸めた値。範囲の外か NaN の欄があれば抜ける作用と、[`Lossless::kept_whole`] を足す
    /// - 変える: self
    fn fixed(&mut self, form: Form, x: V128, to: Fixed, rounding: Rounding) -> Option<V128> {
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
    ///
    /// # 契約
    /// - 後: 計算する欄に、欄ごとの `by` の答えを並べた値
    /// - 変える: self
    fn by_word<F: FnMut(&mut Self, V128) -> V128>(&mut self, form: Form, x: V128, mut by: F) -> V128 {
        let low = by(self, x);
        if form.extent == Extent::Low {
            return low;
        }
        let upper = self.repeated(Lane::D, x, 1);
        let high = by(self, upper);
        self.arranged(Lane::D, [low, high], |at| at.wrapping_mul(2))
    }

    /// 一つの要素だけで決まる演算。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない演算なら `None`
    /// - 後: `form` の欄が、参照実行器の unary と同じ値 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    fn float_unary(&mut self, op: FloatUnary, form: Form, n: V128) -> Option<V128> {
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
                let value = self.whole(size, rounding.unwrap_or(Rounding::Nearest), n)?;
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
                        let value = exec.b.push(Node::Packed(Packed::ToWord(sign(to.signed), size, x)));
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
            FloatUnary::Reciprocal | FloatUnary::ReciprocalRoot | FloatUnary::ReciprocalExponent => return None,
        })
    }

    /// 最下位の要素を比べた答えのフラグ。
    ///
    /// # 契約
    /// - 後: 小さければ N、等しければ Z と C、大きければ C。NaN なら抜ける作用を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Form, [V128; 2]))]
    fn float_flags(&mut self, form: Form, values: [V128; 2]) {
        let [n, m] = values.map(|value| self.source(form, value));
        self.plain();
        self.ordered(form, [n, m]);
        let [less, equal] = [Order::Less, Order::Equal].map(|order| self.b.push(Node::Packed(Packed::Test(order, form.size, [n, m]))));
        self.now.flags.order(self.b, less, equal);
    }

    /// 浮動小数点の命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 ([`lifted`] が偽) なら `None`
    /// - 後: 参照実行器の float::execute と同じ。FPSR の印を変えうるか NaN が関わるなら、命令の前で抜ける作用を足す @test(arm64_blocks_and_their_rewrites_match_the_reference) @test(arm64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    pub(super) fn float(&mut self, inst: Float) -> Option<()> {
        match inst {
            Float::Lanes { op, precision, count, rd, rn, rm } => {
                let form = Form::new(precision, count)?;
                let values = [self.v(rd), self.v(rn), self.second(form.shape.lane, rm)];
                let value = self.float_binary(op, form, values);
                self.finish(form.shape, rd, value);
            }
            Float::Pairs { op, precision, count, rd, rn, rm } => {
                let form = Form::new(precision, count)?;
                let values = [self.v(rn), self.v(rm)];
                let [first, second] = [0u8, 1].map(|odd| self.gathered(form.shape, values, |at| at.wrapping_mul(2).wrapping_add(odd)));
                let value = self.float_binary(op, form, [first, first, second]);
                self.finish(form.shape, rd, value);
            }
            Float::Across { op, precision, count, rd, rn } => {
                let mut value = self.v(rn);
                let mut left = small(count);
                while left > 1 {
                    left = left.wrapping_shr(1);
                    let kept = left.wrapping_sub(1);
                    let [first, second] = [0u8, 1].map(|odd| self.arranged(Lane::of(precision), [value; 2], |at| (at & kept).wrapping_mul(2).wrapping_add(odd)));
                    let form = Form::new(precision, u32::from(left))?;
                    value = self.float_binary(op, form, [first, first, second]);
                }
                self.finish(Shape { lane: Lane::of(precision), count: 1 }, rd, value);
            }
            Float::Fused { precision, negate_product, negate_addend, rd, rn, rm, ra } => {
                let value = self.fused_multiply(Form::new(precision, 1)?, [negate_product, negate_addend], [rn, rm, ra]);
                self.finish(Shape { lane: Lane::of(precision), count: 1 }, rd, value);
            }
            Float::Unary { op, precision, count, rd, rn } => {
                let shape = Shape { lane: Lane::of(precision), count };
                let n = self.v(rn);
                let value = match (Form::new(precision, count), op) {
                    (Some(form), _) => self.float_unary(op, form, n)?,
                    (None, FloatUnary::Move) => n,
                    (None, FloatUnary::Abs | FloatUnary::Neg) => {
                        let sign = self.all(shape.lane, precision.sign());
                        self.both(if op == FloatUnary::Abs { VectorBin::AndNot } else { VectorBin::Xor }, n, sign)
                    }
                    (
                        None,
                        FloatUnary::Root
                        | FloatUnary::Round { .. }
                        | FloatUnary::Reciprocal
                        | FloatUnary::ReciprocalRoot
                        | FloatUnary::ReciprocalExponent
                        | FloatUnary::Compare(_)
                        | FloatUnary::ToFixed(..)
                        | FloatUnary::FromFixed(_),
                    ) => return None,
                };
                self.finish(shape, rd, value);
            }
            Float::Convert { from, to, rounding, count, high, rd, rn } => {
                let (source, form) = (size_of(from)?, Form::new(to, count)?);
                if rounding.is_some() {
                    return None;
                }
                self.plain();
                let n = self.v(rn);
                match source {
                    Size::Single => {
                        let n = if high { self.repeated(Lane::D, n, 1) } else { n };
                        let value = self.promoted(form.extent, n);
                        self.finish(form.shape, rd, value);
                    }
                    Size::Double => {
                        self.steady();
                        let value = self.demoted(form.extent, n);
                        self.kept_narrow(form.extent, n, value);
                        self.set_narrow(form.shape, high, rd, value);
                    }
                }
            }
            Float::Compare { precision, rn, rm, signal: _ } => {
                let form = Form::new(precision, 1)?;
                let m = match rm {
                    Some(rm) => self.v(rm),
                    None => self.every(form.size, 0),
                };
                self.float_flags(form, [self.v(rn), m]);
            }
            Float::ConditionalCompare { precision, cond, rn, rm, otherwise, signal: _ } => {
                let form = Form::new(precision, 1)?;
                let holds = self.now.flags.holds(self.b, cond);
                self.float_flags(form, [self.v(rn), self.v(rm)]);
                self.now.flags.unless(self.b, holds, otherwise);
            }
            Float::Select { precision, cond, rd, rn, rm } => {
                let holds = self.now.flags.holds(self.b, cond);
                let zero = self.b.c(0);
                let mask = self.b.bin(Bin::Sub, zero, holds);
                let mask = self.packed(Packed::Splat(sake_cpu::inst::sse::Lane::Q, mask));
                let value = self.packed(Packed::Pick(mask, [self.v(rn), self.v(rm)]));
                self.finish(Shape { lane: Lane::of(precision), count: 1 }, rd, value);
            }
            Float::ToGpr { precision, to, rounding, rd, rn } => {
                let form = Form::new(precision, 1)?;
                let n = self.v(rn);
                let whole = self.fixed(form, n, to, rounding)?;
                let value = self.b.push(Node::Packed(Packed::ToWord(sign(to.signed), form.size, whole)));
                self.set(rd, to.size, value);
            }
            Float::FromGpr { precision, from, rd, rn } => {
                let form = Form::new(precision, 1)?;
                self.integer_to_float(form, from, rd, rn);
            }
        }
        Some(())
    }

    /// 一度だけ丸める積和 `±ra ± rn × rm`。`negate` は、積と足す値の符号を変えるか。
    ///
    /// # 契約
    /// - 後: 参照実行器の Float::Fused と同じ値
    /// - 変える: self
    ///
    /// 篩型で絞らない: レジスタはどれでも
    #[flux_rs::spec(fn(&mut Self, Form, [bool; 2], [Vreg; 3]) -> V128)]
    fn fused_multiply(&mut self, form: Form, [negate_product, negate_addend]: [bool; 2], [rn, rm, ra]: [Vreg; 3]) -> V128 {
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

    /// 汎用レジスタの整数か固定小数点から変える。
    ///
    /// # 契約
    /// - 後: `rd` を、丸めた値にする
    /// - 変える: self
    fn integer_to_float(&mut self, form: Form, from: Fixed, rd: Vreg, rn: Gpr) {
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
