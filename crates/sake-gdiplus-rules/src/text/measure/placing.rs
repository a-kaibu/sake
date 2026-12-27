//! 行と箱の位置を決める。

use super::*;

impl Ruler {
    /// 行に割り付ける測り方の、左右の余白の和。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 0、他は 682 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub const fn margins(&self) -> i32 {
        if self.typographic { 0 } else { LAID_MARGINS }
    }

    /// 行に割り付ける測り方の、行の高さ。
    ///
    /// # 契約
    /// - 後: 書体の行の高さを丸めた数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn line(&self) -> i32 {
        whole(self.fine(i32::from(self.cells.line)))
    }

    /// 高さ `height` に入る行の数。
    ///
    /// # 契約
    /// - 拒む: 限らなければ `None`
    /// - 後: 高さが正の測れる数なら、`rows` の決め方で入る行の数 @test(sake::guests gdipmeas::the_default_host_matches_windows)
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
pub(super) fn aligned(start: Real, spare: Real, align: u32) -> Real {
    match align {
        0 => start,
        1 => start + spare * Real::HALF,
        _ => start + spare,
    }
}
