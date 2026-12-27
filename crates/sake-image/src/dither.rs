//! ディザと透明度のしきい値のある変換 (IWICFormatConverter)。
//!
//! 全て Windows 実機 (guest/wicdither.golden・guest/wicgrid.golden・guest/wicspread.golden) で測った。
//! - 並べるディザは、絵の中の位置で決まる模様を使う。ハーフトーンのパレットの 8 ビットの索引と、16 ビットに詰めた三色 (4x4 だけ) に働く。
//! - 誤差を散らすディザは、偶数の行を右から、奇数の行を左からたどり、最も近い色との差を 7・3・5・1 の割合で隣と次の行へ渡す。
//! - しきい値より透明な画素は、索引では透明な黒に最も近い色、白黒と 2・4 ビットの灰色では 0 になる。

#[cfg(kani)]
use spreading::{apart, corrected, shares, sum};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub(crate) mod pattern;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use self::pattern::{Cube, packed_offset};
use crate::convert::{Conversion, Read, Refused, Write, pack};
use crate::linear::{Curve, whole};
use crate::palette::{BLACK, Nearest, Palette, Pixel, Predefined, square};
use crate::place::index;
use crate::{Depth, Format};

pub use self::pattern::Pattern;

mod spreading;
mod placed;

use spreading::Spreading;
use placed::{Placed};

/// ディザの種類 (WICBitmapDitherType)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dither {
    /// 最も近い色。
    None,
    /// 並べるディザ。
    Ordered(Pattern),
    /// 誤差を散らす。
    Spread,
}

impl Dither {
    /// WICBitmapDitherType の値のディザ。
    ///
    /// # 契約
    /// - 拒む: 9 以上は `None`
    /// - 後: 0 は無し、1〜7 は並べる模様、8 は誤差を散らす @kani(dither_types_are_numbered)
    #[must_use]
    pub const fn of(value: u32) -> Option<Dither> {
        Some(match value {
            0 => Dither::None,
            1 => Dither::Ordered(Pattern::Bayer4),
            2 => Dither::Ordered(Pattern::Bayer8),
            3 => Dither::Ordered(Pattern::Bayer16),
            4 => Dither::Ordered(Pattern::Spiral4),
            5 => Dither::Ordered(Pattern::Spiral8),
            6 => Dither::Ordered(Pattern::Dual4),
            7 => Dither::Ordered(Pattern::Dual8),
            8 => Dither::Spread,
            _ => return None,
        })
    }
}

/// 透明度のしきい値 (0〜100 の百分率) を、それより小さい透明度の画素を透明にする値にする。
///
/// # 契約
/// - 拒む: 0 から 100 の外と、数でない値は `None`
/// - 後: 255 倍の百分の一を四捨五入した値 @kani(thresholds_round_to_bytes)
#[must_use]
pub fn clear_below(threshold: f64) -> Option<u8> {
    if !(0.0..=100.0).contains(&threshold) {
        return None;
    }
    let [byte, ..] = whole(threshold * 255.0 / 100.0 + 0.5).to_le_bytes();
    Some(byte)
}

/// 絵の一つの行の中の、続いた画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 始めの列。
    pub x: u32,
    /// 行。
    pub y: u32,
    /// 画素の数。
    pub width: u32,
}

/// 次の行へ渡す誤差。変換器ごとに持ち、続きの行の写しへ引き継ぐ。
#[derive(Clone, Debug, Default, Save)]
pub struct Errors {
    /// 続けて写せる行。
    #[save(1)]
    next: Option<u32>,
    /// 写す矩形の左端の一つ前から並ぶ、画素ごとの誤差の 16 倍 (青・緑・赤)。
    #[save(2)]
    cells: Vec<[i32; 3]>,
}

/// 画素の値の決め方。
#[derive(Clone, Debug, Save)]
enum Style {
    /// 画素だけで決まる。
    #[save(1)]
    Plain(#[save(1)] Write),
    /// ハーフトーンの三原色の段を模様で選ぶ。
    #[save(2)]
    Cube(#[save(1)] Pattern, #[save(2)] Cube),
    /// 16 ビットに詰める前に模様を足す。
    #[save(3)]
    Packed(#[save(1)] Write),
    /// 誤差を散らす。
    #[save(4)]
    Spread(#[save(1)] Depth, #[save(2)] Box<Spreading>),
}

/// 変換の道。
#[derive(Clone, Debug, Save)]
enum Route {
    /// 画素だけで決まる変換。
    #[save(1)]
    Plain(#[save(1)] Conversion),
    /// 位置か前の行によって変わる変換。
    #[save(2)]
    Placed(#[save(1)] Box<Placed>),
}

/// 変換の頼み方。
#[derive(Clone, Copy, Debug)]
pub struct Order<'a> {
    /// 元の形式。
    pub from: Format,
    /// 元の絵のパレット (索引の形式のとき)。
    pub source: Option<&'a Palette>,
    /// 先の形式。
    pub to: Format,
    /// 先のパレット (索引の形式のとき)。
    pub target: Option<&'a Palette>,
    /// ディザ。
    pub dither: Dither,
    /// 透明にする画素の透明度の上限 (含まない)。0 なら透明にしない。
    pub clear: u8,
}

/// ディザとしきい値のある変換器。
#[derive(Clone, Debug, Save)]
pub struct Converting {
    #[save(1)]
    from: Format,
    #[save(2)]
    to: Format,
    #[save(3)]
    route: Route,
}

/// 透明な黒に最も近い色の番目。
///
/// # 契約
/// - 後: 四つの成分の二乗の和が最も小さい最初の番目。色が無ければ 0 @test(clear_pixels_take_the_entry_nearest_to_nothing)
fn clearest(palette: &Palette, depth: Depth) -> u8 {
    let (mut best, mut least) = (0, u32::MAX);
    for (at, color) in (0..=depth.mask()).zip(palette.colors()) {
        let [blue, green, red, alpha] = color.to_le_bytes();
        let far = square(blue, 0).wrapping_add(square(green, 0)).wrapping_add(square(red, 0)).wrapping_add(square(alpha, 0));
        if far < least {
            (best, least) = (at, far);
        }
    }
    best
}

impl Converting {
    /// 頼まれた変換。
    ///
    /// # 契約
    /// - 拒む: 要るパレットが無いか、模様を受けない形式とパレットなら断る @test(dithers_work_only_on_coarse_formats)
    /// - 後: 変換。同じ形式なら、ディザもしきい値も見ない @test(dithers_work_only_on_coarse_formats)
    pub fn new(order: Order<'_>) -> Result<Converting, Refused> {
        let Order { from, source, to, target, .. } = order;
        let placed = if from == to { None } else { Placed::new(order)? };
        let route = match placed {
            Some(placed) => Route::Placed(Box::new(placed)),
            None => Route::Plain(Conversion::new(from, source, to, target)?),
        };
        Ok(Converting { from, to, route })
    }

    /// 元の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの元の形式 @test(dithers_work_only_on_coarse_formats)
    #[must_use]
    pub const fn from(&self) -> Format {
        self.from
    }

    /// 先の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの先の形式 @test(dithers_work_only_on_coarse_formats)
    #[must_use]
    pub const fn to(&self) -> Format {
        self.to
    }

    /// バイトをそのまま写す変換か。
    ///
    /// # 契約
    /// - 後: 同じ形式と、値が番目そのものになるパレットへの変換だけ真 @test(gray_palettes_keep_the_bytes)
    #[must_use]
    pub const fn copies(&self) -> bool {
        matches!(&self.route, Route::Plain(conversion) if conversion.copies())
    }

    /// `y` 行目から写すために、先に (左端の列から) たどる行の始まり。たどる行が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 前の行を要らない変換と、前の写しの続きと、始めの行は `None`
    /// - 後: 誤差を散らす変換で、続きでない行からなら 0 行目から @test(skipped_rows_are_walked_again)
    #[must_use]
    pub fn lead(&self, errors: &Errors, y: u32) -> Option<u32> {
        let Route::Placed(placed) = &self.route else { return None };
        let walks = matches!(placed.style, Style::Spread(..)) && errors.next != Some(y) && y > 0;
        walks.then_some(0)
    }

    /// 前の行の誤差を引き継ぐか。引き継ぐなら、源は一行ずつ読む。
    ///
    /// # 契約
    /// - 後: 誤差を散らす変換だけ真 @test(skipped_rows_are_walked_again)
    #[must_use]
    pub fn carries(&self) -> bool {
        matches!(&self.route, Route::Placed(placed) if matches!(placed.style, Style::Spread(..)))
    }

    /// 詰めた一行の、絵の `run` の画素を変える。
    ///
    /// # 契約
    /// - 後: 先の形式で詰めた画素。足りない所は書かない @test(errors_spread_as_measured) @test(patterns_follow_the_place) @test(clear_pixels_take_the_entry_nearest_to_nothing)
    #[flux_rs::spec(fn(&Self, &mut Errors, Run, &[u8], &mut [u8]))]
    pub fn row(&self, errors: &mut Errors, run: Run, source: &[u8], target: &mut [u8]) {
        match &self.route {
            Route::Plain(conversion) => conversion.row(run.width, source, target),
            Route::Placed(placed) => placed.row(errors, run, source, target),
        }
    }
}
