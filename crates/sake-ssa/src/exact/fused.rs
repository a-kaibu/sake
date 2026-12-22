//! 一度だけ丸める積和 `a × b + c`。Wasm の SIMD には決まった答えの積和が無いので、誤差の無い変形で組み立てる。
//!
//! 単精度は、倍精度で正確な積に `c` を足す和を奇数への丸めで求めてから単精度へ丸める (倍精度は単精度の仮数の 2 倍より 2 ビット以上長い
//! ので、二度目の丸めだけが答えを決める)。倍精度は Boldo と Melquiond の方法 (Emulation of FMA and Correctly Rounded Sums: Proved
//! Algorithms Using Rounding to Odd、2008 年) で、積と和の誤差を別に持ち、小さい方の和を奇数へ丸めてから足す。

use sake_cpu::ieee::Size;

use crate::ir::V128;
use crate::ir::vector::{Change, FloatBin, Order, Packed, VectorBin, VectorUn, lane_of};

use super::{Extent, Floats};

/// 倍精度の積の誤差が、下に溢れずに表せる積の絶対値の下の端 (2^-960)。
const LEAST_PRODUCT: u64 = (1023 - 960) << 52;
/// 倍精度の仮数を半分ずつに分ける係数 (2^27 + 1)。
const SPLIT: u64 = 0x41A0_0000_0200_0000;

/// 積和の部品。
pub(crate) trait Fused: Floats {
    /// 倍精度の欄ごとの和・差・積。
    ///
    /// # 契約
    /// - 後: `a op b` の値
    /// - 変える: self
    fn d(&mut self, op: FloatBin, a: V128, b: V128) -> V128 {
        self.float(op, Size::Double, a, b)
    }

    /// 倍精度の和と、その誤差。
    ///
    /// # 契約
    /// - 後: 丸めた和と、丸める前の和との正確な差 (途中で上に溢れれば NaN)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, V128, V128) -> [V128; 2])]
    fn sum(&mut self, a: V128, b: V128) -> [V128; 2] {
        let s = self.d(FloatBin::Add, a, b);
        let from_b = self.d(FloatBin::Sub, s, a);
        let from_a = self.d(FloatBin::Sub, s, from_b);
        let (lost_a, lost_b) = (self.d(FloatBin::Sub, a, from_a), self.d(FloatBin::Sub, b, from_b));
        [s, self.d(FloatBin::Add, lost_a, lost_b)]
    }

    /// 倍精度の値を、積が正確になる二つの半分に分ける。
    ///
    /// # 契約
    /// - 後: 和が `a` の二つの値 (途中で上に溢れれば NaN)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, V128) -> [V128; 2])]
    fn halves(&mut self, a: V128) -> [V128; 2] {
        let split = self.every(Size::Double, SPLIT);
        let scaled = self.d(FloatBin::Mul, split, a);
        let rest = self.d(FloatBin::Sub, scaled, a);
        let high = self.d(FloatBin::Sub, scaled, rest);
        [high, self.d(FloatBin::Sub, a, high)]
    }

    /// 倍精度の積と、その誤差。
    ///
    /// # 契約
    /// - 前: 積は 0 か、絶対値が [`LEAST_PRODUCT`] 以上 @caller
    /// - 後: 丸めた積と、丸める前の積との正確な差 (途中で上に溢れれば NaN)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, V128, V128) -> [V128; 2])]
    fn exact_product(&mut self, a: V128, b: V128) -> [V128; 2] {
        let product = self.d(FloatBin::Mul, a, b);
        let ([a_high, a_low], [b_high, b_low]) = (self.halves(a), self.halves(b));
        let first = self.d(FloatBin::Mul, a_high, b_high);
        let mut error = self.d(FloatBin::Sub, first, product);
        for (x, y) in [(a_high, b_low), (a_low, b_high), (a_low, b_low)] {
            let part = self.d(FloatBin::Mul, x, y);
            error = self.d(FloatBin::Add, error, part);
        }
        [product, error]
    }

    /// 奇数へ丸めた倍精度の和: 割り切れなければ、挟む二つの値のうち仮数の最下位のビットが 1 の方。
    ///
    /// # 契約
    /// - 後: 奇数へ丸めた `a + b`
    /// - 変える: self
    fn odd_sum(&mut self, a: V128, b: V128) -> V128 {
        let [s, error] = self.sum(a, b);
        let lane = lane_of(Size::Double);
        let (zero, one) = (self.every(Size::Double, 0), self.every(Size::Double, 1));
        // 誤差があって偶数なら、誤差の向きの隣の値が奇数: 誤差の符号が和と同じなら大きさを 1 増やし、違えば 1 減らす。
        let inexact = self.d(FloatBin::Compare(Order::NotEqual), error, zero);
        let last = self.lanewise(VectorBin::And, s, one);
        let even = self.lanewise(VectorBin::Equal(lane), last, zero);
        let moves = self.lanewise(VectorBin::And, inexact, even);
        let apart = self.lanewise(VectorBin::Xor, s, error);
        let signs = self.lanewise(VectorBin::Greater(lane), zero, apart);
        let step = self.lanewise(VectorBin::Or, signs, one);
        let step = self.lanewise(VectorBin::And, step, moves);
        self.lanewise(VectorBin::Add(lane), s, step)
    }

    /// 倍精度の欄の積和。
    ///
    /// # 契約
    /// - 後: 一度だけ丸めた `a × b + c`。結果か途中の値が不正確の他の印を変えうるなら抜ける作用を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Extent, V128, [V128; 2]) -> V128)]
    fn fused_double(&mut self, extent: Extent, c: V128, [a, b]: [V128; 2]) -> V128 {
        let size = Size::Double;
        let [high, low] = self.exact_product(a, b);
        let large = self.finite_above(size, high, LEAST_PRODUCT);
        let (a, b) = (self.zeros(size, a), self.zeros(size, b));
        let nothing = self.lanewise(VectorBin::Or, a, b);
        let ok = self.lanewise(VectorBin::Or, large, nothing);
        self.require(size, extent, ok);
        let [middle, rest] = self.sum(c, low);
        let [top, over] = self.sum(high, middle);
        let tail = self.odd_sum(rest, over);
        let value = self.d(FloatBin::Add, top, tail);
        // 正確に 0 になる和の符号は、積と `c` の符号で決まる。
        let zero = self.zeros(size, value);
        let plain = self.d(FloatBin::Add, high, c);
        let value = self.vector(Packed::Pick(zero, [plain, value]));
        self.require_result(size, extent, value, zero)
    }

    /// 単精度の欄の下の二つの積和を、奇数へ丸めた倍精度で求める。
    ///
    /// # 契約
    /// - 後: 倍精度の欄に、奇数へ丸めた `a × b + c`
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, [V128; 3]) -> V128)]
    fn wide_fused(&mut self, values: [V128; 3]) -> V128 {
        let [c, a, b] = values.map(|value| self.vector(Packed::Un(VectorUn::Change(Change::Promote), value)));
        let product = self.d(FloatBin::Mul, a, b);
        self.odd_sum(product, c)
    }

    /// 単精度の欄の積和。
    ///
    /// # 契約
    /// - 後: 一度だけ丸めた `a × b + c`。不正確の他の印を変えうるなら抜ける作用を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Extent, [V128; 3]) -> V128)]
    fn fused_single(&mut self, extent: Extent, values: [V128; 3]) -> V128 {
        let low = self.wide_fused(values);
        let mut value = self.vector(Packed::Un(VectorUn::Change(Change::Demote), low));
        let mut exact = self.zeros(Size::Double, low);
        if extent == Extent::All {
            // 上の二つの欄を下へ移して、同じ計算をする。
            let upper = values.map(|value| self.vector(Packed::Shuffle([value; 2], [8, 9, 10, 11, 12, 13, 14, 15, 8, 9, 10, 11, 12, 13, 14, 15])));
            let high = self.wide_fused(upper);
            let top = self.vector(Packed::Un(VectorUn::Change(Change::Demote), high));
            value = self.vector(Packed::Shuffle([value, top], [0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23]));
            let zeros = self.zeros(Size::Double, high);
            exact = self.vector(Packed::Shuffle([exact, zeros], [0, 1, 2, 3, 8, 9, 10, 11, 16, 17, 18, 19, 24, 25, 26, 27]));
        }
        self.require_result(Size::Single, extent, value, exact)
    }

    /// 一度だけ丸める積和。丸めが既定で、不正確の印は立っているものとする。
    ///
    /// # 契約
    /// - 前: 制御の語は確かめてある @caller
    /// - 後: `extent` の欄が `a × b + c` の値 (他の欄は意味の無い値)。不正確の他の印を変えうるなら抜ける作用を足す @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, Extent, V128, [V128; 2]) -> V128)]
    fn fused(&mut self, size: Size, extent: Extent, c: V128, [a, b]: [V128; 2]) -> V128 {
        match size {
            Size::Single => self.fused_single(extent, [c, a, b]),
            Size::Double => self.fused_double(extent, c, [a, b]),
        }
    }
}

impl<T: Floats> Fused for T {}
