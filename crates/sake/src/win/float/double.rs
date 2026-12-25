//! SSE2 の倍精度の値 [`Double`] と、倍精度の C のランタイムの数学関数。
//!
//! 数学関数は 64 ビットの仮数で求めた値を倍精度へ丸める。UCRT の関数の答えとの差は倍精度の最後のビットまでで、使う側
//! (X3DAudio) は答えを単精度へ丸める。

use core::ops::{Add, Mul};

use sake_cpu::alu::low32;
use sake_cpu::f80::{F80, Function, Pi, Precision, Rounded, Rounding, Trig};
use sake_cpu::ieee::{self, Ieee, Size};
use sake_cpu::inst::sse::Float;
use sake_cpu::sse;

use super::x87::HugeAngle;
use super::{Floats, Raised, Single};

/// 倍精度の値。計算は SSE2 の命令と同じ規則で、演算ごとに倍精度へ丸める。
#[derive(Clone, Copy, Debug)]
#[must_use]
pub(in crate::win) struct Double {
    /// IEEE の倍精度のビット。
    bits: u64,
    /// この値を求めるまでに起きた旗。
    raised: Raised,
    /// 計算の環境。
    floats: Floats,
}

impl Single {
    /// 倍精度に広げた値 (CVTSS2SD)。
    ///
    /// # 契約
    /// - 後: 同じ値。SNaN は静かになる @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (倍精度に全て収まる)
    #[flux_rs::spec(fn(Single) -> Double)]
    pub(in crate::win) fn double(self) -> Double {
        let widened = ieee::convert(Size::Single, Size::Double, u64::from(self.bits), self.floats.mode);
        Double::kept(widened, self.raised, self.floats)
    }
}

impl Double {
    /// 演算の結果 `result` の、それまでの旗が `raised` の値。
    ///
    /// # 契約
    /// - 後: 結果の値で、`raised` に演算の旗を足した旗を持つ @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 結果はどの値でも (載せるだけ)
    #[flux_rs::spec(fn(Ieee, Raised, Floats) -> Double)]
    const fn kept(result: Ieee, raised: Raised, floats: Floats) -> Double {
        Double { bits: result.bits, raised: raised.with(Raised::sse(result.raised)), floats }
    }

    /// 単精度へ丸めた値 (CVTSD2SS)。
    ///
    /// # 契約
    /// - 後: MXCSR の丸め方で単精度へ丸めた値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (収まらなければ無限大か 0 へ丸まる)
    #[flux_rs::spec(fn(Double) -> Single)]
    pub(in crate::win) fn single(self) -> Single {
        let narrowed = ieee::convert(Size::Double, Size::Single, self.bits, self.floats.mode);
        self.floats.single(low32(narrowed.bits)).after(self.raised.with(Raised::sse(narrowed.raised)))
    }

    /// x87 の登録で返った値を単精度へ丸めた値 (FSTP m32)。不正確などの旗は x87 に立つ。
    ///
    /// # 契約
    /// - 後: 制御語の丸めの方向で単精度へ丸めた値 @test(sake::guests x3dscene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (収まらなければ無限大か 0 へ丸まる)
    #[flux_rs::spec(fn(Double) -> Single)]
    pub(in crate::win) fn returned(self) -> Single {
        let (bits, raised, _) = F80::from_f64_bits(self.bits).value.to_f32_bits(self.floats.rounding);
        self.floats.single(bits).after(self.raised.with(Raised::x87(raised)))
    }

    /// 平方根 (SQRTSD)。
    ///
    /// # 契約
    /// - 後: 倍精度へ丸めた平方根。負の値は不定値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (負の値と NaN も規則どおりに計算する)
    #[flux_rs::spec(fn(Double) -> Double)]
    pub(in crate::win) fn root(self) -> Double {
        Double::kept(ieee::sqrt(Size::Double, self.bits, self.floats.mode), self.raised, self.floats)
    }

    /// 符号を変えた値 (符号のビットを XORPS)。
    ///
    /// # 契約
    /// - 後: 符号のビットだけを変えた値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN も符号だけを変える)
    #[flux_rs::spec(fn(Double) -> Double)]
    pub(in crate::win) const fn flipped(self) -> Double {
        Double { bits: self.bits ^ (1 << 63), ..self }
    }

    /// 64 ビットの仮数の答え `result` を倍精度へ丸めた値。
    ///
    /// # 契約
    /// - 後: 最も近い倍精度の値で、`raised` と、倍精度で表せなければ不正確の旗を持つ @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 結果はどの値でも (丸めるだけ)
    #[flux_rs::spec(fn(Rounded, Raised, Floats) -> Double)]
    fn from_wide(result: Rounded, raised: Raised, floats: Floats) -> Double {
        let (bits, inexact, _) = result.value.to_f64_bits(Rounding::Nearest);
        Double { bits, raised: raised.with(Raised::sse(result.raised.with(inexact))), floats }
    }

    /// 三角関数 `function` (sin・cos・tan) の答え。
    ///
    /// # 契約
    /// - 拒む: 角が 2^63 以上の有限の値なら [`HugeAngle`]
    /// - 後: 答えの全ての桁に届く π で簡約し、倍精度へ丸めた値。無限大は不定値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (範囲の外は拒む)
    #[flux_rs::spec(fn(Double, Function) -> Result<Double, HugeAngle>)]
    pub(in crate::win) fn trig(self, function: Function) -> Result<Double, HugeAngle> {
        let angle = F80::from_f64_bits(self.bits).value;
        match angle.trig_by(Pi::Full, function, Rounding::Nearest) {
            Trig::Values(answer, _) => Ok(Double::from_wide(answer, self.raised, self.floats)),
            Trig::OutOfRange => Err(HugeAngle),
        }
    }

    /// `x` に対する `self` の角 (atan2)。
    ///
    /// # 契約
    /// - 後: 象限まで決めた逆正接 atan2(self, x) を倍精度へ丸めた値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (0 と無限大と NaN も規則どおりに計算する)
    #[flux_rs::spec(fn(Double, Double) -> Double)]
    pub(in crate::win) fn angle_from(self, x: Double) -> Double {
        let [y, x_value] = [self, x].map(|side| F80::from_f64_bits(side.bits).value);
        Double::from_wide(x_value.atan2(y, Rounding::Nearest), self.raised.with(x.raised), self.floats)
    }

    /// 余弦が `self` の角 (acos)。
    ///
    /// # 契約
    /// - 後: atan2(√((1-x)(1+x)), x) を倍精度へ丸めた値。1 より大きい絶対値は不定値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (範囲の外は不定値)
    #[flux_rs::spec(fn(Double) -> Double)]
    pub(in crate::win) fn arc_cosine(self) -> Double {
        let (extended, nearest) = (Precision::Extended, Rounding::Nearest);
        let one = F80::from_i64(1);
        let x = F80::from_f64_bits(self.bits).value;
        let (less, more) = (one.sub(x, extended, nearest).value, one.add(x, extended, nearest).value);
        let height = less.mul(more, extended, nearest).value.sqrt(extended, nearest);
        Double::from_wide(x.atan2(height.value, nearest), self.raised, self.floats)
    }
}

/// [`Double`] の二項演算。
macro_rules! double_operator {
    ($trait:ident $method:ident $op:ident) => {
        impl $trait for Double {
            type Output = Double;
            fn $method(self, other: Double) -> Double {
                let result = sse::float(Float::$op, Size::Double, self.bits, other.bits, self.floats.mode);
                Double::kept(result, self.raised.with(other.raised), self.floats)
            }
        }
    };
}
double_operator!(Add add Add);
double_operator!(Mul mul Mul);
