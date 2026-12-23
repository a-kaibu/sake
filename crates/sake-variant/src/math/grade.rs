//! 値の種類から決まる、計算の種類。
//!
//! 全て Windows 実機 (guest/varadd.golden・varsub.golden・varmul.golden・vardiv.golden・varidiv.golden・varmod.golden) で測った。

use super::super::amount::{Kind, Whole};

#[cfg(kani)]
mod proofs;

/// 二つの値の計算。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Sum {
    /// 和。
    Add,
    /// 差。
    Subtract,
    /// 積。
    Multiply,
    /// 商。
    Divide,
    /// 整数の商。
    Whole,
    /// 整数の商の余り。
    Rest,
}

/// 値と計算の種類。後の種類ほど、組になったときに勝つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Grade {
    /// VT_EMPTY。0 の値で、計算の種類にはならない。
    Empty,
    /// VT_UI1。
    Byte,
    /// VT_I2 と VT_BOOL。
    Short,
    /// VT_I4。
    Long,
    /// VT_I8。
    Huge,
    /// VT_R4。
    Single,
    /// VT_R8 と文字列。
    Double,
    /// VT_CY。
    Money,
    /// VT_DATE。
    Date,
    /// VT_DECIMAL。
    Decimal,
}

impl Grade {
    /// 計算できる数の種類 `kind` の値の種類。
    ///
    /// # 契約
    /// - 拒む: 計算できない数の種類 (VT_I1・VT_UI2・VT_UI4・VT_UI8・VT_INT・VT_UINT) は `None`
    /// - 後: 種類の通り @test(sake::guests varadd::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Kind) -> Option<Grade>)]
    #[must_use]
    pub const fn of(kind: Kind) -> Option<Grade> {
        Some(match kind {
            Kind::Whole(Whole::Byte) => Grade::Byte,
            Kind::Whole(Whole::Short) | Kind::Truth => Grade::Short,
            Kind::Whole(Whole::Long) => Grade::Long,
            Kind::Whole(Whole::Huge) => Grade::Huge,
            Kind::Whole(Whole::Tiny | Whole::Word | Whole::Dword | Whole::Wide | Whole::Int | Whole::Uint) => return None,
            Kind::Single => Grade::Single,
            Kind::Double => Grade::Double,
            Kind::Money => Grade::Money,
            Kind::Date => Grade::Date,
            Kind::Decimal => Grade::Decimal,
        })
    }

    /// 種類 `self` と `right` の値の計算 `sum` をする種類。
    ///
    /// # 契約
    /// - 後: VT_EMPTY にはならず、左右を入れ替えても同じ @kani(oleaut_grades)。広い方の種類で、次だけが違う:
    ///   - 整数の商と余りは、VT_I8 が無ければ VT_I4 まで。VT_UI1 になるのは両方が VT_UI1 のときだけ
    ///   - 商は VT_R8。ただし VT_DECIMAL があれば VT_DECIMAL、VT_R4 と 2 バイトまでの整数か VT_R4 なら VT_R4
    ///   - VT_R4 と 4 バイト以上の整数、日時の差と積、通貨と浮動小数点の数の積は VT_R8 @test(sake::guests varadd::the_default_host_matches_windows) @test(sake::guests varsub::the_default_host_matches_windows) @test(sake::guests varmul::the_default_host_matches_windows) @test(sake::guests vardiv::the_default_host_matches_windows) @test(sake::guests varidiv::the_default_host_matches_windows) @test(sake::guests varmod::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, Sum, Grade) -> Grade)]
    #[must_use]
    pub fn with(self, sum: Sum, right: Grade) -> Grade {
        let (low, high) = (self.min(right), self.max(right));
        match (sum, high) {
            (Sum::Whole | Sum::Rest, _) if self == Grade::Huge || right == Grade::Huge => Grade::Huge,
            (Sum::Whole | Sum::Rest, Grade::Byte) if low == Grade::Empty => Grade::Short,
            (Sum::Whole | Sum::Rest, _) if high >= Grade::Long => Grade::Long,
            (Sum::Add | Sum::Subtract | Sum::Multiply | Sum::Whole | Sum::Rest, Grade::Empty) => Grade::Short,
            (Sum::Divide, Grade::Single) if low <= Grade::Short || low == Grade::Single => Grade::Single,
            (_, Grade::Decimal) => Grade::Decimal,
            (Sum::Divide, _) | (Sum::Multiply, Grade::Date) => Grade::Double,
            (Sum::Subtract, Grade::Date) if low == Grade::Date => Grade::Double,
            (Sum::Multiply, Grade::Money) if matches!(low, Grade::Single | Grade::Double) => Grade::Double,
            (_, Grade::Single) if matches!(low, Grade::Long | Grade::Huge) => Grade::Double,
            _ => high,
        }
    }
}
