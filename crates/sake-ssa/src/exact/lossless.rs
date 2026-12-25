//! 計算の誤差を、誤差の無い変形で求める部品と、誤差が無ければ印を変えない計算の条件。
//!
//! 和の誤差は Knuth、積の誤差は Dekker の方法で、同じ大きさの和・差・積だけから正確に求まる。商と平方根は、答えから元の値を作り直した
//! 積に誤差が無く元の値と等しいときに正確。途中で上に溢れれば誤差が NaN になり、誤差が無いとは決して答えない。

use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Lane;

use crate::ir::{V128, Value};
use crate::ir::vector::{Change, FloatBin, FloatUn, Order, Packed, Sign, VectorBin, VectorUn, lane_of};

use super::{Extent, Floats, Rounding};

/// 積の誤差が、下に溢れずに表せる積の絶対値の下の端 (単精度は 2^-98、倍精度は 2^-960)。
///
/// # 契約
/// - 後: 大きさ `size` の下の端のビット
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size) -> u64)]
const fn least_product(size: Size) -> u64 {
    match size {
        Size::Single => (127 - 98) << 23,
        Size::Double => (1023 - 960) << 52,
    }
}

/// 仮数を半分ずつに分ける係数 (単精度は 2^12 + 1、倍精度は 2^27 + 1)。
///
/// # 契約
/// - 後: 大きさ `size` の係数のビット
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size) -> u64)]
const fn splitter(size: Size) -> u64 {
    match size {
        Size::Single => 0x4580_0800,
        Size::Double => 0x41A0_0000_0200_0000,
    }
}

/// 幅 `bits` の整数の値が届かない、2 の冪の指数。
///
/// # 契約
/// - 後: 符号つきなら `bits - 1`、符号なしなら `bits`
///
/// 篩型で絞らない: 幅は 32 か 64 の定数
#[flux_rs::spec(fn(Sign, u32) -> u32)]
pub(crate) const fn magnitude(signed: Sign, bits: u32) -> u32 {
    match signed {
        Sign::Signed => bits.wrapping_sub(1),
        Sign::Unsigned => bits,
    }
}

/// 誤差を求める部品。
pub(crate) trait Lossless: Floats {
    /// 和と、その誤差。
    ///
    /// # 契約
    /// - 後: 丸めた和と、丸める前の和との正確な差 (途中で上に溢れれば NaN)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, V128, V128) -> [V128; 2])]
    fn sum(&mut self, size: Size, a: V128, b: V128) -> [V128; 2] {
        let s = self.float(FloatBin::Add, size, a, b);
        let from_b = self.float(FloatBin::Sub, size, s, a);
        let from_a = self.float(FloatBin::Sub, size, s, from_b);
        let (lost_a, lost_b) = (self.float(FloatBin::Sub, size, a, from_a), self.float(FloatBin::Sub, size, b, from_b));
        [s, self.float(FloatBin::Add, size, lost_a, lost_b)]
    }

    /// 積が正確になる二つの半分に分ける。
    ///
    /// # 契約
    /// - 後: 和が `a` の二つの値 (途中で上に溢れれば NaN)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, V128) -> [V128; 2])]
    fn halves(&mut self, size: Size, a: V128) -> [V128; 2] {
        let split = self.every(size, splitter(size));
        let scaled = self.float(FloatBin::Mul, size, split, a);
        let rest = self.float(FloatBin::Sub, size, scaled, a);
        let high = self.float(FloatBin::Sub, size, scaled, rest);
        [high, self.float(FloatBin::Sub, size, a, high)]
    }

    /// 積と、その誤差。
    ///
    /// # 契約
    /// - 前: 積は 0 か、絶対値が [`least_product`] 以上 ([`Lossless::require_split`]) @caller
    /// - 後: 丸めた積と、丸める前の積との正確な差 (途中で上に溢れれば NaN)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, V128, V128) -> [V128; 2])]
    fn exact_product(&mut self, size: Size, a: V128, b: V128) -> [V128; 2] {
        let product = self.float(FloatBin::Mul, size, a, b);
        let ([a_high, a_low], [b_high, b_low]) = (self.halves(size, a), self.halves(size, b));
        let first = self.float(FloatBin::Mul, size, a_high, b_high);
        let mut error = self.float(FloatBin::Sub, size, first, product);
        for (x, y) in [(a_high, b_low), (a_low, b_high), (a_low, b_low)] {
            let part = self.float(FloatBin::Mul, size, x, y);
            error = self.float(FloatBin::Add, size, error, part);
        }
        [product, error]
    }

    /// 積 `product` の誤差が表せる大きさでなければ抜ける。
    ///
    /// # 契約
    /// - 後: `extent` の欄の `product` が [`least_product`] より大きい有限の値でも、`a` か `b` が 0 でもなければ抜ける作用
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, Extent, V128, [V128; 2]) -> ())]
    fn require_split(&mut self, size: Size, extent: Extent, product: V128, [a, b]: [V128; 2]) {
        let large = self.finite_above(size, product, least_product(size));
        let (a, b) = (self.zeros(size, a), self.zeros(size, b));
        let nothing = self.lanewise(VectorBin::Or, a, b);
        let ok = self.lanewise(VectorBin::Or, large, nothing);
        self.require(size, extent, ok);
    }

    /// 二つの値が等しくなければ抜ける。
    ///
    /// # 契約
    /// - 後: `extent` の欄の一つでも `a` と `b` が違う (NaN を含む) なら抜ける作用
    /// - 変える: self
    fn require_same(&mut self, size: Size, extent: Extent, a: V128, b: V128) {
        let same = self.float(FloatBin::Compare(Order::Equal), size, a, b);
        self.require(size, extent, same);
    }

    /// 不正確の印がまだ立っていないと仮定するなら真。
    ///
    /// # 契約
    /// - 後: 持ち上げの仮定が [`Rounding::Exact`] なら真
    /// - 変える: self
    fn unrounded(&mut self) -> bool {
        self.settled().rounding == Rounding::Exact
    }

    /// 積 `a × b` が正確に `wanted` でなければ抜ける。
    ///
    /// # 契約
    /// - 後: `extent` の欄の一つでも、丸める前の `a × b` が `wanted` と違うか、違わないと確かめられなければ抜ける作用
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, Extent, V128, V128, V128) -> ())]
    fn require_product(&mut self, size: Size, extent: Extent, a: V128, b: V128, wanted: V128) {
        let [product, error] = self.exact_product(size, a, b);
        self.require_split(size, extent, product, [a, b]);
        self.require_same(size, extent, product, wanted);
        let zero = self.every(size, 0);
        self.require_same(size, extent, error, zero);
    }

    /// 和・差・積・商 `r` が `a op b` を丸めた値のとき、印が立っていないと仮定していて、誤差があれば抜ける。
    ///
    /// # 契約
    /// - 前: `op` は和・差・積・商のどれかで、`r` は [`Floats::arithmetic`] の答え @caller
    /// - 後: 仮定が [`Rounding::Exact`] なら、`extent` の欄の一つでも `r` が正確でないときに抜ける作用 @test(exact_x64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, FloatBin, Size, Extent, [V128; 2], V128) -> ())]
    fn kept(&mut self, op: FloatBin, size: Size, extent: Extent, [a, b]: [V128; 2], r: V128) {
        if !self.unrounded() {
            return;
        }
        match op {
            FloatBin::Mul => self.require_product(size, extent, a, b, r),
            FloatBin::Div => self.require_product(size, extent, r, b, a),
            FloatBin::Sub => {
                let b = self.vector(Packed::Un(VectorUn::Float(FloatUn::Neg, size), b));
                self.kept(FloatBin::Add, size, extent, [a, b], r);
            }
            FloatBin::Add | FloatBin::Least | FloatBin::Most | FloatBin::Compare(_) => {
                let [_, error] = self.sum(size, a, b);
                let zero = self.every(size, 0);
                self.require_same(size, extent, error, zero);
            }
        }
    }

    /// 平方根 `r` の、[`Lossless::kept`]。
    ///
    /// # 契約
    /// - 前: `r` は [`Floats::root`] の答え @caller
    /// - 後: 仮定が [`Rounding::Exact`] なら、`extent` の欄の一つでも `r` の二乗が `a` でないときに抜ける作用 @test(exact_x64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    fn kept_root(&mut self, size: Size, extent: Extent, a: V128, r: V128) {
        if self.unrounded() {
            self.require_product(size, extent, r, r, a);
        }
    }

    /// 倍精度の `a` を単精度へ狭めた `r` の、[`Lossless::kept`]。
    ///
    /// # 契約
    /// - 前: `r` は [`Floats::demoted`] の答え @caller
    /// - 後: 仮定が [`Rounding::Exact`] なら、`extent` の倍精度の欄の一つでも `r` が `a` と違うときに抜ける作用 @test(exact_x64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    fn kept_narrow(&mut self, extent: Extent, a: V128, r: V128) {
        if self.unrounded() {
            let wide = self.vector(Packed::Un(VectorUn::Change(Change::Promote), r));
            self.require_same(Size::Double, extent, wide, a);
        }
    }

    /// 整数へ丸めた浮動小数点の値 `whole` の、[`Lossless::kept`]。
    ///
    /// # 契約
    /// - 後: 仮定が [`Rounding::Exact`] なら、`extent` の欄の一つでも `whole` が `a` と違うときに抜ける作用 @test(exact_x64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    fn kept_whole(&mut self, size: Size, extent: Extent, a: V128, whole: V128) {
        if self.unrounded() {
            self.require_same(size, extent, whole, a);
        }
    }

    /// 32 ビットの整数の欄 `ints` を単精度にした `r` の、[`Lossless::kept`]。
    ///
    /// # 契約
    /// - 後: 仮定が [`Rounding::Exact`] なら、`extent` の欄の一つでも `r` を整数へ戻した値が `ints` と違うときに抜ける作用 @test(exact_x64_floats_match_the_reference_at_the_edges) @test(exact_arm64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    fn kept_ints(&mut self, signed: Sign, extent: Extent, ints: V128, r: V128) {
        if self.unrounded() {
            // 型の範囲の外へ切り上がった欄は、戻すと端へ飽和して元の値に見える。
            self.require_range(Size::Single, extent, r, signed, magnitude(signed, 32));
            let back = self.vector(Packed::Un(VectorUn::Change(Change::ToInts(signed, Size::Single)), r));
            let same = self.lanewise(VectorBin::Equal(lane_of(Size::Single)), back, ints);
            self.require(Size::Single, extent, same);
        }
    }

    /// 64 ビットの整数 `int` を大きさ `size` にした最下位の欄 `r` の、[`Lossless::kept`]。
    ///
    /// # 契約
    /// - 後: 仮定が [`Rounding::Exact`] なら、`r` を整数へ戻した値が `int` と違うときに抜ける作用 @test(exact_x64_floats_match_the_reference_at_the_edges) @test(exact_arm64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Sign, Size, Value, V128) -> ())]
    fn kept_word(&mut self, signed: Sign, size: Size, int: Value, r: V128) {
        if self.unrounded() {
            // 型の範囲の外へ切り上がった値は、戻すと端へ飽和して元の値に見える。
            self.require_range(size, Extent::Low, r, signed, magnitude(signed, 64));
            let back = self.packed(Packed::ToWord(signed, size, r));
            let [back, int] = [back, int].map(|word| self.vector(Packed::Splat(Lane::Q, word)));
            let same = self.lanewise(VectorBin::Equal(Lane::Q), back, int);
            self.require(Size::Double, Extent::Low, same);
        }
    }

    /// 一度だけ丸める倍精度の積和の、最後の和 `a + b` と、`b` を求めたときの誤差 `lost` の、[`Lossless::kept`]。
    ///
    /// # 契約
    /// - 後: 仮定が [`Rounding::Exact`] なら、`extent` の欄の一つでも `a + b` が正確でないか、`lost` が 0 でないときに抜ける作用 @test(exact_arm64_floats_match_the_reference_at_the_edges)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Extent, [V128; 2], V128) -> ())]
    fn kept_sum(&mut self, extent: Extent, [a, b]: [V128; 2], lost: V128) {
        if self.unrounded() {
            let zero = self.every(Size::Double, 0);
            self.require_same(Size::Double, extent, lost, zero);
            let [_, error] = self.sum(Size::Double, a, b);
            self.require_same(Size::Double, extent, error, zero);
        }
    }
}

impl<T: Floats> Lossless for T {}
