//! 描く先の長さの単位と倍率から、装置の画素を決める規則。

#[cfg(kani)]
mod proofs;

use crate::win::division::ceil_div;
use crate::win::real::Real;

/// 受け取る倍率の下の境 (1e-9 に最も近い単精度の数)。この値も拒む。
const LEAST_SCALE: Real = Real::from_bits(0x3089_705f);
/// 受け取る倍率の最大 (1e9)。
const MOST_SCALE: Real = Real::from_bits(0x4e6e_6b28);
/// 装置の一インチの画素の数。
pub(in crate::win::gdiplus) const DOTS: Real = Real::from_bits(0x42c0_0000);
/// 一インチのポイントの数 (72)。
const POINTS: Real = Real::from_bits(0x4290_0000);
/// 一インチの Document の単位の数 (300)。
const DOCUMENTS: Real = Real::from_bits(0x4396_0000);
/// 一インチのミリメートルの数 (25.4)。
const MILLIMETERS: Real = Real::from_bits(0x41cb_3333);
/// 画素の中の位置の細かさ (16)。
const FINE: Real = Real::from_bits(0x4180_0000);

/// 長さの単位 (`GpUnit`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::gdiplus) enum Unit {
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
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(u32) -> Option<Unit>)]
    pub(in crate::win::gdiplus) const fn of(raw: u32) -> Option<Unit> {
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
    pub(super) const fn number(self) -> u32 {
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
    pub(in crate::win::gdiplus) const fn per_inch(self) -> Option<Real> {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::gdiplus) struct Page {
    /// 単位。
    pub(in crate::win::gdiplus) unit: Unit,
    /// 倍率。
    pub(in crate::win::gdiplus) scale: Real,
}

impl Page {
    /// 作ったときの単位と倍率。
    pub(super) const FIRST: Page = Page { unit: Unit::Display, scale: Real::ONE };

    /// 受け取る倍率か。
    ///
    /// # 契約
    /// - 後: [`LEAST_SCALE`] 以下か [`MOST_SCALE`] より大きければ偽。NaN は真 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    pub(super) const fn accepts(scale: Real) -> bool {
        !scale.at_most(LEAST_SCALE) && !MOST_SCALE.below(scale)
    }

    /// 長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 後: Display は 1、Pixel は倍率、他は倍率に [`DOTS`] を掛けてから一インチの数で割る @test(sake::guests gdipgfx::the_default_host_matches_windows)
    pub(in crate::win::gdiplus) fn dots(self) -> Real {
        match self.unit.per_inch() {
            Some(per_inch) => self.scale * DOTS / per_inch,
            None if self.unit == Unit::Display => Real::ONE,
            None => self.scale,
        }
    }

    /// 長方形 (x, y, 幅, 高さ) を塗ると一つも画素が無いか。
    ///
    /// # 契約
    /// - 後: 横か縦の両端の [`first_pixel`] が、始まりの方が小さくなければ真 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長方形はゲストの値でどの値でも
    #[flux_rs::spec(fn(Self, [Real; 4]) -> bool)]
    pub(in crate::win::gdiplus) fn misses(self, [x, y, width, height]: [Real; 4]) -> bool {
        let dots = self.dots();
        let empty = |start: Real, length: Real| first_pixel(start * dots) >= first_pixel((start + length) * dots);
        empty(x, width) || empty(y, height)
    }
}

/// 位置 `at` から始まる塗りの、始めの画素。終わりの位置なら、塗らない始めの画素。
///
/// # 契約
/// - 後: 1/16 画素の一番近い位置 (同じ近さなら上) へ直してから、画素の境へ切り上げた数。直した位置が 32 ビットに入らないか NaN なら、-2^31 から切り上げる @test(sake::guests gdipgfx::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(Real) -> i32)]
pub(in crate::win::gdiplus) fn first_pixel(at: Real) -> i32 {
    raised((at * FINE).to_int().cast_signed())
}

/// 1/16 画素の位置 `at` を画素の境へ切り上げる。
///
/// # 契約
/// - 後: `at` 以上の最小の 16 の倍数を 16 で割った数 @kani(gdiplus_pixel_edges)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(i32) -> i32)]
fn raised(at: i32) -> i32 {
    ceil_div(at, 16)
}
