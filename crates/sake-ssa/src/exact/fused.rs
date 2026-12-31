//! 一度だけ丸める積和 `a × b + c`。Wasm の SIMD には決まった答えの積和が無いので、誤差の無い変形で組み立てる。
//!
//! 単精度は、倍精度で正確な積に `c` を足す和を奇数への丸めで求めてから単精度へ丸める (倍精度は単精度の仮数の 2 倍より 2 ビット以上長い
//! ので、二度目の丸めだけが答えを決める)。倍精度は Boldo と Melquiond の方法 (Emulation of FMA and Correctly Rounded Sums: Proved
//! Algorithms Using Rounding to Odd、2008 年) で、積と和の誤差を別に持ち、小さい方の和を奇数へ丸めてから足す。

use sake_cpu::ieee::Size;

use crate::ir::V128;
use crate::ir::vector::{Change, FloatBin, Order, Packed, VectorBin, VectorUn, lane_of};

use super::{Extent, Rounding};
use super::lossless::Lossless;

/// 積和の部品。
pub(crate) trait Fused: Lossless {
    /// 倍精度の欄ごとの和・差・積。
    fn d(&mut self, op: FloatBin, a: V128, b: V128) -> V128 {
        self.float(op, Size::Double, a, b)
    }

    /// 奇数へ丸めた倍精度の和: 割り切れなければ、挟む二つの値のうち仮数の最下位のビットが 1 の方。
    #[flux_rs::spec(fn(&mut Self, V128, V128) -> [V128; 2])]
    fn odd_sum(&mut self, a: V128, b: V128) -> [V128; 2] {
        let [s, error] = self.sum(Size::Double, a, b);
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
        [self.lanewise(VectorBin::Add(lane), s, step), error]
    }

    /// 倍精度の欄の積和。
    #[flux_rs::spec(fn(&mut Self, Extent, V128, [V128; 2]) -> V128)]
    fn fused_double(&mut self, extent: Extent, c: V128, [a, b]: [V128; 2]) -> V128 {
        let size = Size::Double;
        let [high, low] = self.exact_product(size, a, b);
        self.require_split(size, extent, high, [a, b]);
        let [middle, rest] = self.sum(Size::Double, c, low);
        let [top, over] = self.sum(Size::Double, high, middle);
        let [tail, lost] = self.odd_sum(rest, over);
        let value = self.d(FloatBin::Add, top, tail);
        self.kept_sum(extent, [top, tail], lost);
        // 正確に 0 になる和の符号は、積と `c` の符号で決まる。
        let zero = self.zeros(size, value);
        let plain = self.d(FloatBin::Add, high, c);
        let value = self.vector(Packed::Pick(zero, [plain, value]));
        self.require_result(size, extent, value, zero)
    }

    /// 単精度の欄の下の二つの積和を、奇数へ丸めた倍精度で求める。
    #[flux_rs::spec(fn(&mut Self, [V128; 3]) -> V128)]
    fn wide_fused(&mut self, values: [V128; 3]) -> V128 {
        let [c, a, b] = values.map(|value| self.vector(Packed::Un(VectorUn::Change(Change::Promote), value)));
        let product = self.d(FloatBin::Mul, a, b);
        let [value, _] = self.odd_sum(product, c);
        value
    }

    /// 単精度の欄の積和。
    #[flux_rs::spec(fn(&mut Self, Extent, [V128; 3]) -> V128)]
    fn fused_single(&mut self, extent: Extent, values: [V128; 3]) -> V128 {
        // 奇数へ丸めた値は、誤差があれば仮数の最下位のビットが 1 で、狭めても必ず誤差が出る。
        let low = self.wide_fused(values);
        let mut value = self.vector(Packed::Un(VectorUn::Change(Change::Demote), low));
        self.kept_narrow(extent, low, value);
        let mut exact = self.zeros(Size::Double, low);
        if extent == Extent::All {
            // 上の二つの欄を下へ移して、同じ計算をする。
            let upper = values.map(|value| self.vector(Packed::Shuffle([value; 2], [8, 9, 10, 11, 12, 13, 14, 15, 8, 9, 10, 11, 12, 13, 14, 15])));
            let high = self.wide_fused(upper);
            let top = self.vector(Packed::Un(VectorUn::Change(Change::Demote), high));
            self.kept_narrow(extent, high, top);
            value = self.vector(Packed::Shuffle([value, top], [0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23]));
            let zeros = self.zeros(Size::Double, high);
            exact = self.vector(Packed::Shuffle([exact, zeros], [0, 1, 2, 3, 8, 9, 10, 11, 16, 17, 18, 19, 24, 25, 26, 27]));
        }
        self.require_result(Size::Single, extent, value, exact)
    }

    /// 実行器の積和で求める。不正確の印は立っているので、確かめるのは他の印を変えないことだけ。
    ///
    /// # 契約
    /// - 前: 丸めの仮定が [`Rounding::Fused`] @caller
    /// - 後: `extent` の欄が `a × b + c` の値。NaN・無限大・最小の正規化数以下の答えと、正確と言えない 0 の答えなら抜ける作用を足す @test(native_fused_sums_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, Size, Extent, V128, [V128; 2]) -> V128)]
    fn fused_native(&mut self, size: Size, extent: Extent, c: V128, [a, b]: [V128; 2]) -> V128 {
        let value = self.vector(Packed::Fused(size, [a, b, c]));
        // 0 の答えが下に溢れたものでないのは、足される値が十分大きい (打ち消すのは正確な和だけ) か、足される値と積の片方が 0 のとき。
        let large = match size {
            Size::Single => 0x2D80_0000,
            Size::Double => 0x20B0_0000_0000_0000,
        };
        let large = self.finite_above(size, c, large);
        let (no_addend, no_a, no_b) = (self.zeros(size, c), self.zeros(size, a), self.zeros(size, b));
        let no_product = self.lanewise(VectorBin::Or, no_a, no_b);
        let nothing = self.lanewise(VectorBin::And, no_addend, no_product);
        let sure = self.lanewise(VectorBin::Or, large, nothing);
        let zero = self.zeros(size, value);
        let exact = self.lanewise(VectorBin::And, zero, sure);
        self.require_result(size, extent, value, exact)
    }

    /// 一度だけ丸める積和。丸めが既定で、不正確の印は仮定 ([`super::Rounding`]) のとおりとする。
    ///
    /// # 契約
    /// - 前: 制御の語は確かめてある @caller
    /// - 後: `extent` の欄が `a × b + c` の値 (他の欄は意味の無い値)。印を変えうるなら抜ける作用を足す @test(arm64_blocks_and_their_rewrites_match_the_reference) @test(exact_arm64_floats_match_the_reference_at_the_edges)
    #[flux_rs::spec(fn(&mut Self, Size, Extent, V128, [V128; 2]) -> V128)]
    fn fused(&mut self, size: Size, extent: Extent, c: V128, [a, b]: [V128; 2]) -> V128 {
        if self.settled().rounding == Rounding::Fused {
            return self.fused_native(size, extent, c, [a, b]);
        }
        match size {
            Size::Single => self.fused_single(extent, [c, a, b]),
            Size::Double => self.fused_double(extent, c, [a, b]),
        }
    }
}

impl<T: Lossless> Fused for T {}
