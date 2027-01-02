//! 描く先の長さの単位と倍率から、装置の画素を決める規則。

#[cfg(kani)]
mod proofs;

use crate::Point;
use crate::arithmetic::Arithmetic;
use crate::grid::first_pixel;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_vector::real::Real;

/// 受け取る倍率の下の境 (1e-9 に最も近い単精度の数)。この値も拒む。
const LEAST_SCALE: Real = Real::from_bits(0x3089_705f);
/// 受け取る倍率の最大 (1e9)。
const MOST_SCALE: Real = Real::from_bits(0x4e6e_6b28);
/// 装置の一インチの画素の数。
pub const DOTS: Real = Real::from_bits(0x42c0_0000);
/// 一インチのポイントの数 (72)。
const POINTS: Real = Real::from_bits(0x4290_0000);
/// 一インチの Document の単位の数 (300)。
const DOCUMENTS: Real = Real::from_bits(0x4396_0000);
/// 一インチのミリメートルの数 (25.4)。
const MILLIMETERS: Real = Real::from_bits(0x41cb_3333);

/// 長さの単位 (`GpUnit`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Unit {
    /// 装置に合わせた単位。絵と画面では画素で、倍率によらない。
    Display,
    /// 画素。
    Pixel,
    /// 1/72 インチ。
    Point,
    /// インチ。
    Inch,
    /// 1/300 インチ。
    Document,
    /// ミリメートル。
    Millimeter,
}

impl Unit {
    /// 番号 `raw` の単位。
    ///
    /// # 契約
    /// - 拒む: 1 から 6 の他 (0 の World も) は `None`
    /// - 後: [`Unit::number`] の逆 @kani(gdiplus_page_units)
    #[must_use]
    pub const fn of(raw: u32) -> Option<Unit> {
        match raw {
            1 => Some(Unit::Display),
            2 => Some(Unit::Pixel),
            3 => Some(Unit::Point),
            4 => Some(Unit::Inch),
            5 => Some(Unit::Document),
            6 => Some(Unit::Millimeter),
            0 | 7.. => None,
        }
    }

    /// 単位の番号。
    ///
    /// # 契約
    /// - 後: 1 から 6 の、単位ごとに違う番号 @kani(gdiplus_page_units)
    #[flux_rs::spec(fn(Unit) -> u32{v: 1 <= v && v <= 6})]
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Unit::Display => 1,
            Unit::Pixel => 2,
            Unit::Point => 3,
            Unit::Inch => 4,
            Unit::Document => 5,
            Unit::Millimeter => 6,
        }
    }

    /// 一インチの、この単位の数。
    ///
    /// # 契約
    /// - 拒む: Display と Pixel は、長さが描く先の画素で決まるので `None`
    /// - 後: ポイントは 72、インチは 1、Document は 300、ミリメートルは 25.4 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[must_use]
    pub const fn per_inch(self) -> Option<Real> {
        match self {
            Unit::Display | Unit::Pixel => None,
            Unit::Point => Some(POINTS),
            Unit::Inch => Some(Real::ONE),
            Unit::Document => Some(DOCUMENTS),
            Unit::Millimeter => Some(MILLIMETERS),
        }
    }
}

/// 長さの単位と倍率。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Page {
    /// 単位。
    pub unit: Unit,
    /// 倍率。
    pub scale: Real,
}

impl Page {
    /// 作ったときの単位と倍率。
    pub const FIRST: Page = Page { unit: Unit::Display, scale: Real::ONE };

    /// 受け取る倍率か。
    ///
    /// # 契約
    /// - 後: [`LEAST_SCALE`] 以下か [`MOST_SCALE`] より大きければ偽。NaN は真 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[must_use]
    pub const fn accepts(scale: Real) -> bool {
        !scale.at_most(LEAST_SCALE) && !MOST_SCALE.below(scale)
    }

    /// 長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 後: Display は 1、Pixel は倍率、他は倍率に [`DOTS`] を掛けてから一インチの数で割る @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[must_use]
    pub fn dots(self) -> Real {
        self.dots_in(Arithmetic::Nearest)
    }

    /// `arithmetic` の丸めで計算した [`Page::dots`]。
    #[must_use]
    pub fn dots_in(self, arithmetic: Arithmetic) -> Real {
        match self.unit.per_inch() {
            Some(per_inch) => arithmetic.quotient(arithmetic.product(self.scale, DOTS), per_inch),
            None if self.unit == Unit::Display => Real::ONE,
            None => self.scale,
        }
    }

    /// 長方形 (x, y, 幅, 高さ) を塗ると一つも画素が無いか。
    ///
    /// # 契約
    /// - 後: 横か縦の両端の [`first_pixel`] が、始まりの方が小さくなければ真 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[must_use]
    pub fn misses(self, [x, y, width, height]: [Real; 4]) -> bool {
        let dots = self.dots();
        let empty = |start: Real, length: Real| first_pixel(start * dots) >= first_pixel((start + length) * dots);
        empty(x, width) || empty(y, height)
    }
}

/// 単位の付いた長さ。単位の番号は World (0) も持てる (フォントとペン)。
#[derive(Clone, Copy, Debug)]
pub struct Length {
    /// 長さ。
    pub value: Real,
    /// 単位の番号 (`GpUnit`)。
    pub unit: u32,
}

impl Length {
    /// 単位の一インチの数。
    ///
    /// # 契約
    /// - 拒む: World と Display と Pixel は `None`
    #[must_use]
    pub fn per_inch(self) -> Option<Real> {
        Unit::of(self.unit).and_then(Unit::per_inch)
    }

    /// 長さ 1 の画素の数が `dots` の描く先の、長さの単位での大きさ (フォントの em)。
    ///
    /// # 契約
    /// - 後: 一インチの数を持たない単位は長さのまま。他は [`DOTS`] を一インチの数と `dots` で順に割った値を掛ける
    #[must_use]
    pub fn sized(self, dots: Real) -> Real {
        self.per_inch().map(|per_inch| self.value * (DOTS / per_inch / dots)).absent(Absent::NotFound, self.value)
    }

    /// 一インチが `dpi` 画素の描く先の画素の数。
    ///
    /// # 契約
    /// - 拒む: 一インチの数を持たない単位は `None`
    #[must_use]
    pub fn pixels(self, dpi: Real) -> Option<Real> {
        self.per_inch().map(|per_inch| self.value * dpi / per_inch)
    }

    /// LOGFONT に書く em の画素の数。
    ///
    /// # 契約
    /// - 後: 一インチの数を持つ単位は [`DOTS`] の [`Length::pixels`]、他は長さの `page` 倍 (`page` は描く先の長さ 1 の画素の数)
    #[must_use]
    pub fn em(self, page: Real) -> Real {
        self.pixels(DOTS).absent(Absent::NotFound, self.value * page)
    }

    /// 長さ 1 が `dots` 画素の面での、画素で表したペンの太さ。
    ///
    /// # 契約
    /// - 後: World は `dots` 倍、他は倍率 1 の [`Page::dots`] 倍
    #[must_use]
    pub fn stroked(self, dots: Real) -> Real {
        self.value * Unit::of(self.unit).map(|unit| Page { unit, scale: Real::ONE }.dots()).absent(Absent::NotFound, dots)
    }
}

/// 均等な拡大の下の移動。
#[derive(Clone, Copy, Debug)]
pub struct Shift {
    /// 倍率。
    pub zoom: Real,
    /// 移動。
    pub by: Point,
}

impl Shift {
    /// 長さ 1 が `dots` 画素の面で、移動が横も縦も整数の画素になるか。
    ///
    /// # 契約
    /// - 後: 両方向の `移動 * dots` が、それを切り下げた値と等しければ真
    #[must_use]
    pub fn whole_pixels(self, dots: Real) -> bool {
        [self.by.x, self.by.y].iter().all(|moved| {
            let pixels = *moved * dots;
            Real::from_int(pixels.floored()).equals(pixels)
        })
    }

    /// 長方形 (左, 上, 幅, 高さ) の左上に、倍率で割った移動を足したもの。
    ///
    /// # 契約
    /// - 後: 幅と高さは変わらない
    #[must_use]
    pub fn moved(self, [x, y, width, height]: [Real; 4]) -> [Real; 4] {
        [x + self.by.x / self.zoom, y + self.by.y / self.zoom, width, height]
    }
}

#[cfg(test)]
mod tests;

/// ページの長さ 1 の画素の数と、変換の倍率。
#[derive(Clone, Copy, Debug)]
pub struct Zoomed {
    /// ページの長さ 1 の画素の数。
    pub page: Real,
    /// 変換の倍率。
    pub zoom: Real,
}

impl Zoomed {
    /// 世界の長さ 1 の画素の数。
    #[must_use]
    pub fn dots(self) -> Real {
        self.page * self.zoom
    }
}

/// LOGFONT の高さの欄に書く、em の画素の数 `em` の値 (負の整数)。
#[must_use]
pub fn logfont_height(em: Real) -> u32 {
    em.to_int().wrapping_neg()
}
