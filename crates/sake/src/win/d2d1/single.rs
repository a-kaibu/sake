//! 単精度の値を、x86 の SSE の命令と同じビットで計算する型。
//!
//! Rust の `f32` の演算は、NaN の符号と中身を決めない (同じ式でも実行する機械で変わりうる)。Direct2D の関数は NaN も
//! 決まったビットで返すので、値はビットの並びで持ち、演算は sake-cpu の SSE の規則 ([`ieee`]) だけを通す。

use core::cmp::Ordering;

use sake_cpu::alu::low32;
use sake_cpu::f80::{F80, Function, Rounding, Trig};
use sake_cpu::ieee::{self, Mode, Size};

use crate::win::ctx::FromArg;

/// 符号のビット。
const SIGN: u32 = 0x8000_0000;

/// 単精度の値 (ビットの並び)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Single(u32);

impl FromArg for Single {
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        Single(raw)
    }
}

impl Single {
    /// 0。
    pub(super) const ZERO: Single = Single(0);
    /// 1。
    pub(super) const ONE: Single = Single::of(1.0);
    /// 無効な演算の結果の NaN (x86 の不定値)。
    pub(super) const INDEFINITE: Single = Single(0xFFC0_0000);

    /// 定数 `value` の値。
    ///
    /// # 契約
    /// - 後: `value` のビット
    #[flux_rs::spec(fn(f32) -> Single)]
    pub(super) const fn of(value: f32) -> Single {
        Single(value.to_bits())
    }

    /// ビットの並び `bits` の値。
    ///
    /// # 契約
    /// - 後: `bits` のままの値 @kani(d2d_sign_and_class)
    ///
    /// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(u32) -> Single)]
    pub(super) const fn from_bits(bits: u32) -> Single {
        Single(bits)
    }

    /// ビットの並び。
    ///
    /// # 契約
    /// - 後: ビットの並び @kani(d2d_sign_and_class)
    ///
    /// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(Single) -> u32)]
    pub(super) const fn bits(self) -> u32 {
        self.0
    }

    /// NaN か。
    ///
    /// # 契約
    /// - 後: NaN なら `true` @kani(d2d_sign_and_class)
    #[flux_rs::spec(fn(Single) -> bool)]
    pub(super) const fn is_nan(self) -> bool {
        f32::from_bits(self.0).is_nan()
    }

    /// 有限か (NaN でも無限大でもない)。
    ///
    /// # 契約
    /// - 後: 有限なら `true` @kani(d2d_sign_and_class)
    #[flux_rs::spec(fn(Single) -> bool)]
    pub(super) const fn is_finite(self) -> bool {
        f32::from_bits(self.0).is_finite()
    }

    /// 0 か (符号によらない)。
    ///
    /// # 契約
    /// - 後: 0 か -0 なら `true` @kani(d2d_sign_and_class)
    #[flux_rs::spec(fn(Single) -> bool)]
    pub(super) const fn is_zero(self) -> bool {
        self.0 & !SIGN == 0
    }

    /// 符号を返した値 (XORPS)。
    ///
    /// # 契約
    /// - 後: 符号のビットだけを返した値 (NaN も中身を保つ) @kani(d2d_sign_and_class)
    #[flux_rs::spec(fn(Single) -> Single)]
    pub(super) const fn negated(self) -> Single {
        Single(self.0 ^ SIGN)
    }

    /// 和 (ADDSS)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた和。NaN があれば先の NaN を静かにしたもの @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(super) fn plus(self, other: Single) -> Single {
        Single(low32(ieee::add(Size::Single, u64::from(self.0), u64::from(other.0), false, Mode::NEAREST).bits))
    }

    /// 差 (SUBSS)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた差。NaN があれば先の NaN を静かにしたもの @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(super) fn minus(self, other: Single) -> Single {
        Single(low32(ieee::add(Size::Single, u64::from(self.0), u64::from(other.0), true, Mode::NEAREST).bits))
    }

    /// 積 (MULSS)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた積。NaN があれば先の NaN を静かにしたもの @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(super) fn times(self, other: Single) -> Single {
        Single(low32(ieee::mul(Size::Single, u64::from(self.0), u64::from(other.0), Mode::NEAREST).bits))
    }

    /// 商 (DIVSS)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた商。NaN があれば先の NaN を静かにしたもの @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(super) fn over(self, other: Single) -> Single {
        Single(low32(ieee::div(Size::Single, u64::from(self.0), u64::from(other.0), Mode::NEAREST).bits))
    }

    /// 平方根 (SQRTSS)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた平方根。NaN なら静かにしたもの、負なら不定値 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single) -> Single)]
    pub(super) fn root(self) -> Single {
        Single(low32(ieee::sqrt(Size::Single, u64::from(self.0), Mode::NEAREST).bits))
    }

    /// `other` より小さいか (COMISS)。
    ///
    /// # 契約
    /// - 後: 二つに順序があり `other` より小さければ `true` (NaN があれば `false`、-0 と 0 は等しい) @kani(d2d_order)
    #[flux_rs::spec(fn(Single, Single) -> bool)]
    pub(super) fn below(self, other: Single) -> bool {
        ieee::compare(Size::Single, u64::from(self.0), u64::from(other.0), false, false).0 == Some(Ordering::Less)
    }

    /// 倍精度へ広げた値 (CVTSS2SD)。
    ///
    /// # 契約
    /// - 後: 等しい倍精度の値 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single) -> f64)]
    pub(super) fn widened(self) -> f64 {
        f64::from_bits(ieee::convert(Size::Single, Size::Double, u64::from(self.0), Mode::NEAREST).bits)
    }

    /// 倍精度の値 `value` を丸めた値 (CVTSD2SS)。
    ///
    /// # 契約
    /// - 後: `value` に最も近い単精度の値 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(f64) -> Single)]
    pub(super) fn rounded(value: f64) -> Single {
        Single(low32(ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits))
    }

    /// 単精度の剰余 (fmodf)。
    ///
    /// # 契約
    /// - 後: 0 へ切り捨てた商の余り (正確な値、符号は `self` のもの)。`self` が NaN なら静かにしたもの、無限大なら不定値 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(super) fn remainder(self, by: Single) -> Single {
        self.unsettled().unwrap_or_else(|| Single::of(libm::fmodf(f32::from_bits(self.0), f32::from_bits(by.0))))
    }

    /// 有限でない引数の剰余の結果。
    ///
    /// # 契約
    /// - 拒む: 有限なら `None` (値は関数が計算する)
    /// - 後: NaN なら静かにしたもの、無限大なら不定値 @kani(d2d_remainder_of_non_finite)
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(Single) -> Option<Single>)]
    pub(super) const fn unsettled(self) -> Option<Single> {
        if self.is_finite() {
            None
        } else if self.is_nan() {
            Some(Single(self.0 | QUIET))
        } else {
            Some(Single::INDEFINITE)
        }
    }

    /// 三角関数 `function` の値。Windows の d2d1.dll は x87 の命令 (FSIN・FCOS・FPTAN) で求めるので、66 ビットの π で
    /// 簡約した値になり、大きい角では正しい値からずれる。絶対値が 2^63 以上の角は先に FPREM1 で [`REDUCTION`] の余りにする。
    ///
    /// # 契約
    /// - 後: ラジアンの角の、x87 の正弦・余弦・正接を丸めた値。NaN なら静かにしたもの、無限大なら不定値 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Function) -> Single)]
    pub(super) fn trig(self, function: Function) -> Single {
        let mut angle = F80::from_f32_bits(self.0).value;
        loop {
            match angle.trig(function, Rounding::Nearest) {
                Trig::Values(value, _) => return Single(value.value.to_f32_bits(Rounding::Nearest).0),
                Trig::OutOfRange => angle = angle.remainder(REDUCTION, true).value.value,
            }
        }
    }

    /// `exponent` 乗。倍精度で計算して丸める。
    ///
    /// # 契約
    /// - 後: `self` の `exponent` 乗に最も近い値 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(super) fn power(self, exponent: Single) -> Single {
        Single::rounded(libm::pow(self.widened(), exponent.widened()))
    }
}

/// 静かな NaN の印。
const QUIET: u32 = 0x0040_0000;

/// x87 の三角関数が受け付けない大きさの角を簡約する法: FLDPI の値 (64 ビットの仮数の π) の 2^62 倍。
pub(super) const REDUCTION: F80 = F80 { significand: 0xC90F_DAA2_2168_C235, sign_exponent: 0x403E };
