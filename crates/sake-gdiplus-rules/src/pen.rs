//! 線を引くペン (GpPen) の状態と、線の形を決める値 (guest/gdippen.golden、guest/gdipdraw.golden)。

pub mod compound;
pub mod dash;
pub mod ends;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_vector::real::Real;

use crate::cap::Cap;
use crate::page::Length;
use crate::pen::compound::Compound;
use crate::pen::dash::Dash;
use crate::pen::ends::Ends;
use crate::stroke::Nib;

/// 線を引くペン。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pen {
    /// 色 (ARGB)。
    color: u32,
    /// 太さ。確かめないので、負の数も NaN もある。
    width: Real,
    /// 太さの単位 (`GpUnit`)。
    unit: u32,
    /// 線の端と継ぎ目。
    pub ends: Ends,
    /// 点線。
    pub dash: Dash,
    /// 線の分け方。
    pub compound: Compound,
    /// 始めと終わりに付けた端の写し。
    pub customs: [Option<Cap>; 2],
}

/// 作るペンの指定。
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// 色 (ARGB)。
    pub color: u32,
    /// 太さ。
    pub width: Real,
    /// 太さの単位の番号 (`GpUnit`)。
    pub unit: u32,
}

/// 描く先の長さの単位 (UnitWorld)。
const WORLD: u32 = 0;
/// 画素 (UnitPixel)。
pub const PIXEL: u32 = 2;
/// 画面の点 (UnitDisplay)。ペンの太さには使えない。
const DISPLAY: u32 = 1;
/// 単位の番号の最大 (UnitMillimeter)。
const LAST_UNIT: u32 = 6;

impl Pen {
    /// 指定 `spec` のペン。
    ///
    /// # 契約
    /// - 拒む: 単位が 1 (UnitDisplay) か 6 より大きければ `None` @kani(gdiplus_pen_units)
    /// - 後: 色と太さをそのまま持つ @test(sake_gdiplus_rules::pen::tests::a_pen_answers_from_its_color_width_and_unit)
    #[must_use]
    pub const fn of(Spec { color, width, unit }: Spec) -> Option<Pen> {
        if unit <= LAST_UNIT && unit != DISPLAY { Some(Pen { color, width, unit, ends: Ends::INITIAL, dash: Dash::SOLID, compound: Compound::NONE, customs: [None, None] }) } else { None }
    }

    /// 長さ 1 が `dots` 画素の描く先で、線の形を決める値。
    ///
    /// # 契約
    /// - 後: 太さは [`Pen::dots`] と [`Pen::width`]、他はペンの単位と色の性質 @test(sake_gdiplus_rules::pen::tests::a_pen_answers_from_its_color_width_and_unit)
    #[must_use]
    pub fn nib(&self, dots: Real) -> Nib {
        Nib { thickness: self.dots(dots), width: self.width(), scales: self.scales(), opaque: self.is_opaque(), widens: self.widens() }
    }

    /// 色 (ARGB)。
    #[must_use]
    pub const fn color(&self) -> u32 {
        self.color
    }

    /// 色を `color` にする。
    ///
    /// # 契約
    /// - 後: 色だけが変わる @proptest(sake_gdiplus_rules::pen::tests::a_setter_changes_only_its_value)
    pub const fn set_color(&mut self, color: u32) {
        self.color = color;
    }

    /// 太さを `width` にする。確かめないので、負の数も NaN も持つ。
    ///
    /// # 契約
    /// - 後: 太さだけが変わる @proptest(sake_gdiplus_rules::pen::tests::a_setter_changes_only_its_value)
    pub const fn set_width(&mut self, width: Real) {
        self.width = width;
    }

    /// 単位を `unit` にする。
    ///
    /// # 契約
    /// - 拒む: [`Pen::of`] が拒む単位なら、変えずに偽
    /// - 後: 単位だけが変わって真 @proptest(sake_gdiplus_rules::pen::tests::a_setter_changes_only_its_value)
    pub const fn set_unit(&mut self, unit: u32) -> bool {
        let allowed = unit <= LAST_UNIT && unit != DISPLAY;
        if allowed {
            self.unit = unit;
        }
        allowed
    }

    /// 持っている太さ (そのまま)。
    #[must_use]
    pub const fn stored_width(&self) -> Real {
        self.width
    }

    /// 単位の番号。
    #[must_use]
    pub const fn unit(&self) -> u32 {
        self.unit
    }

    /// 不透明か。
    #[must_use]
    pub const fn is_opaque(&self) -> bool {
        let [.., alpha] = self.color.to_le_bytes();
        alpha == u8::MAX
    }

    /// 線に使う太さ。
    ///
    /// # 契約
    /// - 後: 負の太さは 1。他はそのまま (NaN も) @test(sake_gdiplus_rules::pen::tests::a_pen_answers_from_its_color_width_and_unit)
    #[must_use]
    pub const fn width(&self) -> Real {
        if self.width.below(Real::ZERO) { Real::ONE } else { self.width }
    }

    /// 太さが、描く先の長さの単位に従うか。
    #[must_use]
    pub const fn scales(&self) -> bool {
        self.unit == WORLD
    }

    /// 1.5 画素より太い線を描けるか。
    ///
    /// # 契約
    /// - 後: UnitWorld か UnitPixel なら真。Windows は、他の単位の太い線を何も描かずに Ok で終える @test(sake_gdiplus_rules::pen::tests::a_pen_answers_from_its_color_width_and_unit)
    #[must_use]
    pub const fn widens(&self) -> bool {
        self.unit <= PIXEL
    }

    /// 長さ 1 が `dots` 画素の面での、画素で表した太さ。
    ///
    /// # 契約
    /// - 後: UnitWorld なら [`Pen::width`] の `dots` 倍、他は単位だけで決まる画素の数を掛けた値 @test(sake_gdiplus_rules::pen::tests::a_pen_answers_from_its_color_width_and_unit)
    #[must_use]
    pub fn dots(&self, dots: Real) -> Real {
        Length { value: self.width(), unit: self.unit }.stroked(dots)
    }
}
