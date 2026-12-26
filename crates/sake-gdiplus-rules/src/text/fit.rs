//! 文章の行の中の字の位置の計算: 詰め方、左右の余り、画素への丸め。

#[cfg(test)]
mod tests;

use crate::decoration::settled_at;
use crate::grid::first_pixel;
use crate::text::measure::{GRID, Ruler, whole};
use crate::text::spread::{Cell, inner};
use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::floor_div;
use sake_vector::real::Real;

/// 字の墨の端を数える、1 画素の数 (gdi32 の字の形の `POINT`)。
pub const POINTS_PER_PIXEL: i64 = 64;
/// [`POINTS_PER_PIXEL`] の実数。
const POINTS: Real = Real::from_bits(0x4280_0000);
/// 画素の 1/6 で数える、1 画素の数。
const SIXTHS_PER_PIXEL: i64 = 6;
/// 同じ数の実数。
const SIXTHS: Real = Real::from_bits(0x40c0_0000);
/// 詰めない行の、測った幅から引く余り (1/16 画素)。
const SLACK: Real = Real::from_bits(0x3d80_0000);
/// 塗る所が送り幅からはみ出す行の、測った幅から引く余り (3/64 画素)。
const SPILL: Real = Real::from_bits(0x3d40_0000);

/// 一字の形の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    /// 送り幅の画素の数。
    pub step: i32,
    /// 塗る所の右の端の、画素の 1/[`POINTS_PER_PIXEL`] の数。塗る所が無ければ 0。
    pub edge: i64,
    /// 塗る所の左の端の数。単位は同じ。
    pub near: i64,
}

/// 位置 `value` の画素。
///
/// # 契約
/// - 後: 一番近い画素の境 @test(the_pixel_is_within_half) @test(sake::guests gdipstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[must_use]
pub fn pixel(value: Real) -> i64 {
    i64::from(whole(value))
}

/// 画素の 1/[`POINTS_PER_PIXEL`] で数えた右の余り `past` の、塗る所の右の端を横の標本の数で数え直した画素の数。
///
/// # 契約
/// - 拒む: 大き過ぎる余りなら `None`
/// - 後: 画素の 1/6 の一番近い数、同じ近さなら小さい方 @test(the_sampled_spill_is_within_a_twelfth) @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも
#[must_use]
pub fn sampled(past: i64) -> Option<Real> {
    let spill = Real::from_int(i32::try_from(past).ok()?.checked_neg()?);
    Some((Real::from_int(whole(spill * SIXTHS / POINTS)) / SIXTHS).minus())
}

/// 送り幅を足して並べた字 `letters` の右の余り。画素の 1/[`POINTS_PER_PIXEL`] で数える。
///
/// # 契約
/// - 後: 送り幅の和から、最も右まで塗る字の右の端を引いた長さ。字が無ければ 0 @test(the_tail_is_what_the_last_step_leaves) @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも
#[must_use]
pub fn tail(letters: impl IntoIterator<Item = Letter>) -> i64 {
    let mut end = 0_i64;
    let mut reach: Option<i64> = None;
    for letter in letters {
        let ink = end.saturating_add(letter.edge);
        reach = Some(reach.map(|reach| reach.max(ink)).absent(Absent::Unset, ink));
        end = end.saturating_add(i64::from(letter.step).saturating_mul(POINTS_PER_PIXEL));
    }
    reach.map(|reach| end.saturating_sub(reach)).absent(Absent::Empty, 0)
}

/// 行の端の側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 左。
    Left,
    /// 右。
    Right,
}

/// 字の寸法を設計の単位で扱う大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Design {
    /// em の設計の単位の数。
    pub upm: i64,
    /// 設計の単位を画素の 1/16 にする 16.16 の倍率の、画素 1/16 あたりの値。
    pub scale: i64,
    /// 送り幅を決めた em の画素の数。
    pub ppem: u32,
}

impl Design {
    /// 端 `side` の字から内へ順に並べた `letters` の墨が、送り幅の内に残す画素の 1/16 の数の一番小さい値。はみ出せば負。
    ///
    /// DirectWrite の GDI と同じ幅の字の寸法 (`GetGdiCompatibleGlyphMetrics`) と同じ値を使う。塗る所の端は画素の 1/6 に丸める。
    ///
    /// # 契約
    /// - 後: 端の字から送り幅を足しながら取った余白の一番小さい値。余白と送り幅は設計の単位に丸めてから `scale` で画素にする。字が無ければ 0
    ///   @test(an_outer_letter_with_room_does_not_overhang) @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    pub fn reach(self, side: Side, letters: impl IntoIterator<Item = Letter>) -> i64 {
        let ppem = i64::from(self.ppem);
        let sixth = |at: i64| floor_div(at.saturating_mul(SIXTHS_PER_PIXEL).saturating_add(POINTS_PER_PIXEL / 2), POINTS_PER_PIXEL);
        let designed = |length: i64, per: i64| {
            let whole = ppem.saturating_mul(per);
            let rounded = floor_div(length.saturating_abs().saturating_mul(self.upm).saturating_mul(2).saturating_add(whole), whole.saturating_mul(2));
            rounded.saturating_mul(length.signum())
        };
        let sixteenths = |units: i64| units.saturating_mul(self.scale) / 0x1000;
        let (mut along, mut least) = (0_i64, None::<i64>);
        for letter in letters {
            let step = i64::from(letter.step);
            let bearing = match side {
                Side::Left => sixth(letter.near),
                Side::Right => step.saturating_mul(SIXTHS_PER_PIXEL).saturating_sub(sixth(letter.edge)),
            };
            let at = along.saturating_add(sixteenths(designed(bearing, SIXTHS_PER_PIXEL)));
            least = Some(least.map(|least| least.min(at)).absent(Absent::Unset, at));
            along = along.saturating_add(sixteenths(designed(step, 1)));
        }
        least.absent(Absent::Empty, 0)
    }
}

/// 字を足すだけの行で、命令の決めた送り幅で入れてよい画素の数を決める大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 形を作った em の画素の数。
    pub ppem: u32,
    /// em の画素の数。
    pub em: Real,
}

impl Room {
    /// 測った幅が `width` 画素の並びに入れてよい画素の数。`past` は画素の 1/[`POINTS_PER_PIXEL`] で数えた右の余り。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる余りなら `None`
    /// - 後: 余りがあれば、測った幅から 1/16 画素を引いて丸めた数に、1/6 に丸めた余りの画素の数と 1 を足す。
    ///   塗る所が送り幅からはみ出せば、はみ出す長さと 3/64 画素を引いてから丸める @test(without_a_tail_the_room_is_the_rounded_width) @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn of(self, width: Real, past: i64) -> Option<i64> {
        let near = sampled(past)?;
        if near.below(Real::ZERO) {
            return Some(pixel(width + Real::from_int(i32::try_from(past).ok()?) / POINTS - SPILL));
        }
        let ppem = Real::from_int(i32::try_from(self.ppem).ok()?);
        let units = Real::from_int(whole(near * GRID / ppem));
        Some(pixel(width - SLACK).saturating_add(i64::from((units * self.em / GRID).floored())).saturating_add(1))
    }
}

/// 位置の測り方の単位の長さを、画素の長さにする大きさ。
#[derive(Clone, Copy)]
pub struct Lengths<'a> {
    /// 測り方。
    pub ruler: &'a Ruler,
    /// 長さ 1 の画素の数。
    pub dots: Real,
}

impl Lengths<'_> {
    /// 長さ `units` の画素の数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに入らなければ `None`
    /// - 後: [`Ruler::world`] に `dots` を掛けた長さ @test(sake::guests gdippace::the_default_host_matches_windows) @test(strung_places_follow_the_widths)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn pixels(self, units: i64) -> Option<Real> {
        i32::try_from(units).ok().map(|units| self.ruler.world(units) * self.dots)
    }
}

/// 字を足すだけの行の並びを置くもの。
#[derive(Clone, Copy, Debug)]
pub struct Advances<'a> {
    /// 字ごとの寸法。
    pub cells: &'a [Cell],
    /// 字ごとの画素の幅。
    pub widths: &'a [i64],
    /// 並びの始まりの画素の位置。
    pub origin: Real,
    /// 1 画素を分ける、字の形の細かさ。
    pub parts: i32,
}

/// 置いた字の位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strung {
    /// 字ごとの位置。画素を `parts` に分けた数。
    pub places: Vec<i64>,
    /// 始めと終わりの空白を除いた字の、左右の端。字が無ければ無い。
    pub ends: Option<[Real; 2]>,
}

impl Advances<'_> {
    /// 字の位置を並べる。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる長さなら `None`
    /// - 後: 始めの空白は測った幅の和を形の細かさに丸めた所、後は画素に丸めた始まりに幅を足した所 @test(strung_places_follow_the_widths) @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    pub fn strung(&self, lengths: Lengths<'_>) -> Option<Strung> {
        let inside = inner(self.cells);
        let parts = i64::from(self.parts);
        let start = pixel(self.origin).saturating_mul(parts);
        let mut places = Vec::with_capacity(self.cells.len());
        let fine = |width: Real| i64::from(settled_at(width, self.parts));
        let mut leading = 0_i64;
        for cell in self.cells.iter().take(inside.start) {
            places.push(start.saturating_add(fine(lengths.pixels(leading)?)));
            leading = leading.saturating_add(cell.nominal);
        }
        let mut at = start.saturating_add(fine(lengths.pixels(leading)?));
        let mut used = 0_i64;
        for (index, step) in self.widths.iter().enumerate().skip(inside.start) {
            places.push(at);
            at = at.saturating_add(step.saturating_mul(parts));
            if index < inside.end {
                used = used.saturating_add(*step);
            }
        }
        let from = Real::from_int(whole(self.origin)) + lengths.pixels(leading)?;
        let to = from + Real::from_int(i32::try_from(used).ok()?);
        Some(Strung { places, ends: (used > 0).then_some([from, to]) })
    }
}

/// 文章の長方形 `[x, y, 幅, 高さ]` が切る画素の範囲 [列, 行]。
///
/// # 契約
/// - 後: 正の幅か高さの向きだけ、両端の [`first_pixel`] の範囲 @test(only_positive_sides_clip) @test(sake::guests gdipstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はゲストの値でどの値でも
#[must_use]
pub fn clipped([left, top, width, height]: [Real; 4]) -> [Option<(i64, i64)>; 2] {
    [(left, width), (top, height)].map(|(from, length)| {
        Real::ZERO.below(length).then(|| (i64::from(first_pixel(from)), i64::from(first_pixel(from + length))))
    })
}
