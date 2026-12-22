//! x87 の登録の値 [`Wide`] の、平方根・三角関数・逆正接・比較の命令。

use core::cmp::Ordering;

use sake_cpu::f80::{Function, Trig};

use super::{Raised, Wide};

/// 引数が三角関数の命令の範囲 (2^63 より小さい) の外にある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct HugeAngle;

impl Wide {
    /// 平方根 (FSQRT)。
    ///
    /// # 契約
    /// - 後: 制御語の精度へ丸めた平方根。負の値は不定値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (負の値と NaN も規則どおりに計算する)
    #[flux_rs::spec(fn(Wide) -> Wide)]
    pub(in crate::win) fn root(self) -> Wide {
        let Wide { value, raised, floats } = self;
        Wide::kept(value.sqrt(floats.precision, floats.rounding), raised, floats)
    }

    /// `x` に対する `self` の角 (FPATAN)。
    ///
    /// # 契約
    /// - 後: 象限まで決めた逆正接 atan2(self, x) @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (0 と無限大と NaN も規則どおりに計算する)
    #[flux_rs::spec(fn(Wide, Wide) -> Wide)]
    pub(in crate::win) fn angle_from(self, x: Wide) -> Wide {
        let raised = self.raised.with(x.raised);
        Wide::kept(x.value.atan2(self.value, self.floats.rounding), raised, self.floats)
    }

    /// 余弦が `self` の角 (msvcrt の _CIacos)。
    ///
    /// # 契約
    /// - 後: 登録の上の atan2(√((1-x)(1+x)), x)。1 より大きい絶対値は不定値。旗は x87 だけに立つ @test(sake::guests x3dscene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (範囲の外は不定値)
    #[flux_rs::spec(fn(Wide) -> Wide)]
    pub(in crate::win) fn arc_cosine(self) -> Wide {
        let one = self.floats.integer(1);
        ((one - self) * (one + self)).root().angle_from(self)
    }

    /// 三角関数 `function` (FSIN・FCOS・FPTAN) の一つ目の答え。
    ///
    /// # 契約
    /// - 拒む: 引数が 2^63 以上なら [`HugeAngle`]
    /// - 後: 64 ビットの仮数へ丸めた値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (範囲の外は拒む)
    #[flux_rs::spec(fn(Wide, Function) -> Result<Wide, HugeAngle>)]
    pub(in crate::win) fn trig(self, function: Function) -> Result<Wide, HugeAngle> {
        let Wide { value, raised, floats } = self;
        match value.trig(function, floats.rounding) {
            Trig::Values(answer, _) => Ok(Wide::kept(answer, raised, floats)),
            Trig::OutOfRange => Err(HugeAngle),
        }
    }

    /// `other` との大小 (NaN なら `None`) と、比べるまでに起きた旗 (FCOMI)。
    ///
    /// # 契約
    /// - 後: 大小と、二つの値の旗に比較の旗を足したもの @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (NaN は比べられない)
    #[flux_rs::spec(fn(Wide, Wide) -> (Option<Ordering>, Raised))]
    pub(in crate::win) fn order(self, other: Wide) -> (Option<Ordering>, Raised) {
        let (order, raised) = self.value.compare(other.value, true);
        (order, self.raised.with(other.raised).with(Raised::x87(raised)))
    }
}
