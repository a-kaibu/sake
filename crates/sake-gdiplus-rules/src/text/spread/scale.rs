//! 画素の幅を字の単位にする。

use super::*;

/// 行に割り付ける細かさと画素の換算。
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    /// em の画素の数。
    pub em: Real,
}

impl Scale {
    /// `pixels` 画素の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 一番近い整数 @test(sake::guests gdippace::the_default_host_matches_windows)
    #[must_use]
    pub fn units(self, pixels: Real) -> i64 {
        i64::from(whole(pixels * GRID / self.em))
    }

    /// 行に割り付ける細かさの長さ `units` の、1 画素を `parts` に分けた数。32 ビットに入らない長さは `None`。
    ///
    /// # 契約
    /// - 拒む: `units` が 32 ビットに入らなければ `None`
    /// - 後: 一番近い整数 @test(sake::guests gdippace::the_default_host_matches_windows)
    #[must_use]
    pub fn parts(self, units: i64, parts: i32) -> Option<i64> {
        i32::try_from(units).ok().map(|units| i64::from(whole(Real::from_int(units) * self.em / GRID * Real::from_int(parts))))
    }

    /// 字 `cells` の並びの、足りない幅 (em の 1/2048)。始めと終わりの空白は数えない。
    ///
    /// # 契約
    /// - 後: 測った幅の和から、命令の決めた幅の和を引いた長さ @test(sake::guests gdippace::the_default_host_matches_windows)
    #[must_use]
    pub fn missing(self, cells: &[Cell]) -> i64 {
        let inside = inner(cells);
        let within = cells.iter().take(inside.end).skip(inside.start);
        within.fold(0_i64, |sum, cell| sum.saturating_add(cell.nominal).saturating_sub(self.hinted(cell)))
    }

    /// 字 `cell` の、命令の決めた送り幅 (em の 1/2048)。
    ///
    /// # 契約
    /// - 後: [`Scale::units`] の長さ @test(sake::guests gdippace::the_default_host_matches_windows)
    fn hinted(self, cell: &Cell) -> i64 {
        self.units(Real::from_int(cell.step))
    }

    /// 字 `cells` の並びの幅を `change` だけ変える、一字ごとの幅 (em の 1/2048)。
    ///
    /// # 契約
    /// - 後: 始めの空白は、字の間を広げない測った幅。間の空白は [`blank_width`] の幅。残りは字の間の 1 画素ずつで吸う。
    ///   変えなければ、間の字はどれも命令の決めた幅 @test(sake::guests gdippace::the_default_host_matches_windows)
    #[must_use]
    pub fn fit_laid(self, cells: &[Cell], change: i64) -> Vec<i64> {
        let mut widths: Vec<i64> = cells.iter().map(|cell| self.hinted(cell)).collect();
        let gaps = gaps(cells);
        for (width, cell) in widths.iter_mut().zip(cells).take(gaps.inside.start) {
            *width = cell.untracked;
        }
        if change == 0 {
            return widths;
        }
        let mut change = change;
        let grain = self.units(Real::ONE);
        if gaps.count > 0 {
            let width = self.hinted(&gaps.first);
            let set = blank_width(&gaps, change, width);
            for place in &gaps.places {
                if let Some(width) = widths.get_mut(*place) {
                    *width = set;
                }
            }
            change = change.saturating_sub(set.saturating_sub(width).saturating_mul(gaps.count));
        }
        let joints = joints(cells, gaps.inside);
        let count = counted(&joints);
        if change < 0 {
            nudge_last(&mut widths, &joints, grains(change, grain), grain.saturating_neg());
        } else {
            // 全ての間が吸う画素と、前の間だけが吸う 1 画素。
            let each = floor_div(change, count.saturating_mul(grain));
            let more = grains(change.saturating_sub(each.saturating_mul(count).saturating_mul(grain)), grain).saturating_sub(1);
            for (at, place) in (0..).zip(&joints) {
                if let Some(width) = widths.get_mut(*place) {
                    *width = width.saturating_add(each.saturating_add(i64::from(at < more)).saturating_mul(grain));
                }
            }
        }
        widths
    }
}
