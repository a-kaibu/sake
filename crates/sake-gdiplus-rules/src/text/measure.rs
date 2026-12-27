//! 文章の大きさの数の決まり方。guest/gdipsize.golden と guest/gdipmeas.golden の全ての答えと一ビットまで一致する。

use sake_num::{Absent, OrAbsent as _};
use crate::font::cells::Cells;
use crate::text::layout::{Fit, Tabs};
use sake_vector::real::Real;

/// 活字の並べ方の他で、字の間を広げる倍率 (1.03)。
const TRACKING: Real = Real::from_bits(0x3f83_d70a);
/// 太字を作るときに広げる幅の、em に対する割合 (0.02)。
const EMBOLDENED: Real = Real::from_bits(0x3ca3_d70a);
/// 行に割り付ける測り方の、em の細かさ (2048)。
pub const GRID: Real = Real::from_bits(0x4500_0000);
/// em が細かさと同じ書体。
const GRID_EM: u16 = 2048;
/// 字を足すだけの測り方の、左右の余白の em に対する割合 (1/6)。
const MARGIN: Real = Real::from_bits(0x3e2a_aaab);
/// 行に割り付ける測り方の、左右の余白の和。
const LAID_MARGINS: i32 = 682;
/// 高さに足す余白の、em に対する割合の逆数 (8)。
const PADDING: Real = Real::from_bits(0x4100_0000);
/// 行の高さの四分の一。
const QUARTERS: i64 = 4;

/// 測り方を決めるフォントの値。
#[derive(Clone, Copy, Debug)]
pub struct Ruler {
    /// 描く先の長さの単位の、em の大きさ。
    pub size: Real,
    /// 書体の寸法。
    pub cells: Cells,
    /// 活字の並べ方 (字の間を広げず、余白を置かない) か。
    pub typographic: bool,
}

/// 書体の細かさの送り幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Advance {
    /// hmtx の幅。
    pub units: u16,
    /// 太字を作るために広げるか。
    pub bold: bool,
}

/// 文章を置く所。
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// 左・上・幅・高さ。
    pub rect: [Real; 4],
    /// 行の向きの位置 (0 から 2)。
    pub align: u32,
    /// 行の並ぶ向きの位置 (0 から 2)。
    pub line_align: u32,
    /// 答えを幅と高さで切るか。
    pub clips: bool,
}

/// 幅の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// 限らない。
    Free,
    /// 左右の余白を除いた幅。
    Of(i64),
    /// 負の幅で、一字も入らない。
    Nothing,
}

/// 行の数の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    /// 限らない (削らない並べ方)。
    Any,
    /// 全て入る行だけ (LineLimit)。
    Whole,
    /// 四分の一が入る行も。
    Quarter,
}

/// 測った答え: 左・上・幅・高さと、入った字の数と行の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// 左・上・幅・高さ。
    pub bounds: [Real; 4],
    /// 長方形で切らない左と上。
    pub corner: [Real; 2],
    /// 入った字の数。
    pub letters: usize,
    /// 行の数。
    pub lines: usize,
}

impl Size {
    /// 文章の無い答え。
    pub const NONE: Size = Size { bounds: [Real::ZERO; 4], corner: [Real::ZERO; 2], letters: 0, lines: 0 };
}

/// 一番近い整数 (同じ近さなら大きい方)。
///
/// # 契約
/// - 後: NaN と 32 ビットに入らない数は -2^31 @test(sake::guests gdipsize::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも
#[must_use]
pub fn whole(value: Real) -> i32 {
    value.to_int().cast_signed()
}

/// 送り幅の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widths {
    /// 書体の細かさ (字を足すだけの一行)。
    Designed,
    /// 行に割り付ける細かさ。
    Laid,
}

/// 一つの字の送り幅。
#[derive(Clone, Copy, Debug)]
pub struct Advanced {
    /// 送り幅。
    pub width: i64,
    /// 単位。
    pub widths: Widths,
    /// 描く先の長さ 1 の画素の数。
    pub dots: Real,
}

impl Ruler {
    /// 字の間を広げる倍率。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 1、他は 1.03 @test(sake::guests gdipsize::the_default_host_matches_windows)
    const fn tracking(&self) -> Real {
        if self.typographic { Real::ONE } else { TRACKING }
    }

    /// 書体の em の細かさ。
    ///
    /// # 契約
    /// - 後: 0 でない em @test(sake::guests gdipsize::the_default_host_matches_windows)
    fn em(&self) -> Real {
        Real::from_int(i32::from(self.cells.em))
    }

    /// 字を足すだけの測り方のできる大きさか。`dots` は描く先の長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 後: em の画素の数が、書体の em の細かさ以下なら真。NaN は偽 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn sums(&self, dots: Real) -> bool {
        (self.size * dots).at_most(self.em())
    }

    /// 行に割り付ける測り方の数が 32 ビットに入る大きさか。
    ///
    /// # 契約
    /// - 後: 行の高さが正なら真 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn is_measurable(&self) -> bool {
        self.size.is_finite() && self.fineness().is_finite() && self.line() > 0
    }

    /// 書体の細かさの長さ `units` の、描く先の長さ。
    ///
    /// # 契約
    /// - 後: em の大きさを掛けてから em で割った数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn world(&self, units: i32) -> Real {
        Real::from_int(units) * self.size / self.em()
    }

    /// 描く先の長さ 1 の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 2048 を em の大きさで割った数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn fineness(&self) -> Real {
        GRID / self.size
    }

    /// 始めの幅 `first` と間隔 `widths` のタブの位置。位置が 32 ビットに入らなければ `None`。
    ///
    /// # 契約
    /// - 後: 始めの幅と間隔を順に足した位置を、行に割り付ける細かさに丸めた位置。最後の間隔は丸めて持つ @test(tab_stops_do_not_go_back) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    #[must_use]
    pub fn stops(&self, first: Real, widths: &[Real]) -> Option<Tabs> {
        let grid = |stop: Real| Some(self.gridded(stop)).filter(|units| *units >= 0).map(i64::from);
        let mut at = first;
        let mut stops = Vec::new();
        for width in widths {
            at = at + *width;
            stops.push(grid(at)?);
        }
        Some(Tabs { stops, last: grid(widths.last().copied().absent(Absent::Empty, Real::ZERO))? })
    }

    /// 画素の位置 `from` の字の、後ろの画素の位置。
    ///
    /// # 契約
    /// - 後: `from` に送り幅を画素に直して足した数 @test(an_advance_moves_forward) @test(sake::guests gdiphk::the_default_host_matches_windows)
    #[must_use]
    pub fn ahead(&self, from: Real, advance: Advanced) -> Real {
        let units = match i32::try_from(advance.width) {
            Ok(units) => units,
            Err(std::num::TryFromIntError { .. }) => i32::MAX,
        };
        let long = match advance.widths {
            Widths::Designed => self.world(units),
            Widths::Laid => Real::from_int(units) / self.fineness(),
        };
        from + long * advance.dots
    }

    /// 書体の細かさの長さ `units` の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 掛ける順まで Windows と同じ数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    fn fine(&self, units: i32) -> Real {
        Real::from_int(units) * (self.size / self.em() * self.fineness())
    }

    /// 送り幅 `width` を、太字なら em の 0.02 だけ広げた幅。
    ///
    /// # 契約
    /// - 後: 太字でなければそのままの幅 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    fn emboldened(&self, width: Advance) -> i32 {
        i32::from(width.units).saturating_add(if width.bold { whole(self.em() * EMBOLDENED) } else { 0 })
    }

    /// 送り幅 `width` の字の、字を足すだけの測り方の幅 (書体の細かさ)。
    ///
    /// # 契約
    /// - 後: 太字の幅を足してから、字の間を広げて丸めた幅 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    #[must_use]
    pub fn summed(&self, width: Advance) -> i32 {
        whole(Real::from_int(self.emboldened(width)) * self.tracking())
    }

    /// 送り幅 `width` の字の、行に割り付ける測り方の幅。`tracked` なら字の間を広げる。
    ///
    /// # 契約
    /// - 後: em が 2048 の書体の太字は丸める前に、他の書体の太字は丸めた後に広げた幅 @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    #[must_use]
    pub fn laid(&self, width: Advance, tracked: bool) -> i64 {
        let tracking = if tracked { self.tracking() } else { Real::ONE };
        if self.cells.em == GRID_EM {
            return i64::from(whole(self.fine(self.emboldened(width)) * tracking));
        }
        let widened = if width.bold { i64::from(self.cells.em.saturating_sub(1).wrapping_div(50)) } else { 0 };
        i64::from(whole(self.fine(i32::from(width.units)) * tracking)).saturating_add(widened)
    }

    /// 描く先の長さ `value` の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 丸めた長さ。NaN と 32 ビットに入らない数は -2^31 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[must_use]
    pub fn gridded(&self, value: Real) -> i32 {
        whole(value * self.fineness())
    }

    /// 高さに足す余白。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 0、他は em の大きさの 1/8 @test(sake::guests gdipsize::the_default_host_matches_windows)
    fn padding(&self) -> Real {
        if self.typographic { Real::ZERO } else { self.size / PADDING }
    }

    /// 行に割り付ける測り方の、行の幅の上限。
    ///
    /// # 契約
    /// - 後: 幅が 0 に丸まるか、負でない測れない数なら限らない。負なら一字も入らない。他は左右の余白を除いた、0 以上の幅 @kani(gdiplus_text_rooms) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はゲストの値でどの値でも
    #[must_use]
    pub fn room(&self, width: Real) -> Room {
        match self.gridded(width) {
            0 => Room::Free,
            _ if width.below(Real::ZERO) => Room::Nothing,
            i32::MIN => Room::Free,
            units => Room::Of(i64::from(units).saturating_sub(i64::from(self.margins())).max(0)),
        }
    }

    /// 行に割り付ける測り方の、左右の余白の和。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 0、他は 682 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの決まった数
    #[must_use]
    pub const fn margins(&self) -> i32 {
        if self.typographic { 0 } else { LAID_MARGINS }
    }

    /// 行に割り付ける測り方の、行の高さ。
    ///
    /// # 契約
    /// - 後: 書体の行の高さを丸めた数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 高さは書体の値でどの値でも
    #[must_use]
    pub fn line(&self) -> i32 {
        whole(self.fine(i32::from(self.cells.line)))
    }

    /// 高さ `height` に入る行の数。
    ///
    /// # 契約
    /// - 拒む: 限らなければ `None`
    /// - 後: 高さが正の測れる数なら、`rows` の決め方で入る行の数 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 高さはゲストの値でどの値でも
    #[must_use]
    pub fn rows(&self, height: Real, rows: Rows) -> Option<usize> {
        let units = self.gridded(height);
        if !Real::ZERO.below(height) || units < 0 {
            return None;
        }
        let (units, line) = (i64::from(units), i64::from(self.line()));
        let count = match rows {
            Rows::Any => None,
            Rows::Whole => units.checked_div(line),
            Rows::Quarter => units.saturating_mul(QUARTERS).saturating_add(line.saturating_mul(QUARTERS.wrapping_sub(1))).checked_div(line.saturating_mul(QUARTERS)),
        };
        count.and_then(|count| usize::try_from(count).ok())
    }

    /// 字を足すだけの測り方の、左か右の余白。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 0、他は em の 1/6 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn margin(&self) -> Real {
        if self.typographic { Real::ZERO } else { self.size * MARGIN }
    }

    /// 字を足すだけの測り方の答え。`widths` は字ごとの [`Ruler::summed`] の幅、`blanks` はそのうち数えない終わりの空白の数。
    ///
    /// # 契約
    /// - 拒む: 幅が正で文章が入らず、`fitting` なら `None` (行に割り付ける)
    /// - 後: 幅の和に余白を足し、終わりの空白を一つずつ引いた一行 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    #[must_use]
    pub fn sum(&self, widths: &[i32], blanks: usize, place: Place, fitting: bool) -> Option<Size> {
        let [left, top, width, height] = place.rect;
        let margin = self.margin();
        let mut inked = self.world(widths.iter().fold(0_i32, |sum, width| sum.wrapping_add(*width)));
        if fitting && Real::ZERO.below(width) && width.below(inked + margin + margin) {
            return None;
        }
        for blank in widths.iter().rev().take(blanks) {
            inked = inked - self.world(*blank);
        }
        let used = inked + margin + margin;
        let tall = self.world(i32::from(self.cells.ascent).saturating_add(i32::from(self.cells.descent))) + self.padding();
        let mut bounds = [aligned(left, width - used, place.align), aligned(top, height - tall, place.line_align), used, tall];
        let corner = [bounds[0], bounds[1]];
        if place.clips {
            if Real::ZERO.below(width) && width.below(used) {
                bounds = [left, bounds[1], width, bounds[3]];
            }
            if Real::ZERO.below(height) && height.below(tall) {
                bounds = [bounds[0], bounds[1], bounds[2], height];
            }
        }
        Some(Size { bounds, corner, letters: widths.len(), lines: 1 })
    }

    /// 余白の他の幅が `width` の行の、長方形の左から余白の始まりまでの長さ。どちらも行に割り付ける細かさ。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットに入らなければ `None`
    /// - 後: 余った長さを、行の向きの位置の分だけ 0 の方へ丸めた数。限らない幅は 0 とみなす @test(sake::guests gdipmeas::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn shift(&self, width: i64, place: Place) -> Option<i32> {
        let [_, _, across, _] = place.rect;
        let given = match self.room(across) {
            Room::Free => 0,
            Room::Of(_) | Room::Nothing => self.gridded(across),
        };
        let spare = i64::from(given).checked_sub(width)?.checked_sub(i64::from(self.margins()))?;
        i32::try_from(i64::from(place.align).checked_mul(spare)?.wrapping_div(2)).ok()
    }

    /// 行に割り付けた `lines` 行を縦の位置 `place.line_align` に置くときの、長方形の上から一行目の上までの長さ (行に割り付ける細かさ)。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットに入らなければ `None`
    /// - 後: 上寄せは 0。他は、高さと、行の高さの和に余白を足した長さを、それぞれ一番近い整数にした差。中央はその 0 の方へ丸めた半分
    ///   (gdiplus.dll の FullTextImager::LogicalToXY) @test(sake::guests gdipva::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn lowered(&self, lines: usize, place: Place) -> Option<i32> {
        if place.line_align == 0 {
            return Some(0);
        }
        let [_, _, _, height] = place.rect;
        let text = Real::from_int(i32::try_from(lines).ok()?.checked_mul(self.line())?) / self.fineness() + self.padding();
        let nearest = |length: Real| (length * self.fineness() + Real::HALF).floored();
        let spare = nearest(height).checked_sub(nearest(text))?;
        Some(if place.line_align == 1 { spare.checked_div(2)? } else { spare })
    }

    /// 行に割り付けた `fit` の答え。`None` なら負の幅で一字も入らない。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットに入らなければ `None`
    /// - 後: 左右の余白を足した最も広い行の幅と、行の高さの和に余白を足した高さ @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn boxed(&self, fit: Option<Fit>, place: Place) -> Option<Size> {
        let [left, top, width, height] = place.rect;
        let shown = fit.filter(|fit| fit.lines > 0);
        let (used, shift) = match shown {
            Some(fit) => (i32::try_from(fit.width).ok()?.checked_add(self.margins())?, self.shift(fit.width, place)?),
            None => (0, 0),
        };
        let fineness = self.fineness();
        let (start, end) = (Real::from_int(shift) / fineness, Real::from_int(shift.checked_add(used)?) / fineness);
        let wide = end - start;
        let tall = match fit {
            Some(fit) => Real::from_int(i32::try_from(fit.lines).ok()?.checked_mul(self.line())?) / fineness + self.padding(),
            None => Real::ZERO,
        };
        let mut bounds = [left + start, aligned(top, height - tall, place.line_align), wide, tall];
        let corner = [bounds[0], bounds[1]];
        if place.clips {
            if Real::ZERO.below(width) && width.below(wide) {
                bounds = [left, bounds[1], width, bounds[3]];
            }
            if Real::ZERO.below(height) && height.below(tall) {
                bounds = [bounds[0], top, bounds[2], height];
            }
        }
        Some(Size { bounds, corner, letters: fit.map(|fit| fit.letters).absent(Absent::Empty, 0), lines: fit.map(|fit| fit.lines).absent(Absent::Empty, 0) })
    }
}

/// 始まり `start` から、余った長さ `spare` の中で位置 `align` に置いた始まり。
///
/// # 契約
/// - 後: 0 は始まりのまま、1 は余りの半分、2 は余りだけ後ろ @test(sake::guests gdipsize::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも
fn aligned(start: Real, spare: Real, align: u32) -> Real {
    match align {
        0 => start,
        1 => start + spare * Real::HALF,
        _ => start + spare,
    }
}

#[cfg(test)]
mod tests {
    use super::{Advanced, Ruler, Widths};
    use crate::font::cells::Cells;
    use proptest::prelude::*;
    use sake_vector::real::Real;

    proptest! {
        #[test]
        fn an_advance_moves_forward(size in 1i32..200, from in -500i32..500, width in 0i64..5000, laid: bool) {
            let ruler = Ruler { size: Real::from_int(size), cells: Cells { em: 16, ascent: 12, descent: 4, line: 16 }, typographic: true };
            let widths = if laid { Widths::Laid } else { Widths::Designed };
            let end = ruler.ahead(Real::from_int(from), Advanced { width, widths, dots: Real::ONE });
            let forward = Real::from_int(from).at_most(end);
            prop_assert!(forward);
        }

        #[test]
        fn tab_stops_do_not_go_back(size in 1i32..200, first in 0i32..500, widths in prop::collection::vec(0i32..500, 0..8)) {
            let ruler = Ruler { size: Real::from_int(size), cells: Cells { em: 16, ascent: 12, descent: 4, line: 16 }, typographic: true };
            let widths: Vec<Real> = widths.into_iter().map(Real::from_int).collect();
            let tabs = ruler.stops(Real::from_int(first), &widths).unwrap();
            prop_assert_eq!(tabs.stops.len(), widths.len());
            let ordered = tabs.stops.is_sorted();
            prop_assert!(ordered);
            prop_assert!(tabs.last >= 0);
        }
    }
}
