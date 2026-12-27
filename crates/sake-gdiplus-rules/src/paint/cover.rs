//! 塗る画素と、画素ごとの塗る標本の数。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use sake_num::{host_len, len64};
use crate::paint::area::Area;
use crate::paint::shape::Shape;
use crate::paint::mix::low_word;

/// 絵の一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// 上から数えた行。
    pub y: u32,
    /// 絵の幅。
    pub width: u32,
}

/// 一つの行の、続く画素の塗り。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Strip {
    /// 始めの画素。
    pub first: u32,
    /// 画素ごとの、塗る標本の数。
    pub counts: Vec<u32>,
}

impl Strip {
    /// 塗る画素。
    #[must_use]
    pub fn columns(&self) -> Range<u32> {
        self.first..self.first.wrapping_add(low_word(len64(self.counts.len())))
    }

    /// 範囲 `columns` の外を塗らない並び。
    ///
    /// # 契約
    /// - 後: 範囲の中の画素の数は変わらず、外は 0 @kani(gdiplus_clipped_strips)
    #[must_use]
    pub fn trimmed(mut self, columns: &Range<u32>) -> Strip {
        let head = host_len(columns.start.saturating_sub(self.first)).min(self.counts.len());
        let tail = host_len(columns.end.saturating_sub(self.first)).min(self.counts.len());
        self.counts.iter_mut().take(head).for_each(|count| *count = 0);
        self.counts.iter_mut().skip(tail).for_each(|count| *count = 0);
        self
    }

    /// 塗る画素の色を、範囲 `across` の中の列だけ `of` に聞いて並べる。外は 0。
    ///
    /// GDI+ は切り抜いてから塗る行の色を作るので、行の最初の画素で丸める拾い方 (双三次) は切り抜きの端から始まる。
    ///
    /// # 契約
    /// - 拒む: `of` の失敗
    /// - 後: 塗る画素の数の並びで、範囲の中は `of` の色 @proptest(sake_gdiplus_rules::paint::tests::colors_are_asked_for_the_clipped_columns)
    pub fn over<E>(&self, across: &Range<u32>, of: impl FnOnce(Range<u32>) -> Result<Vec<u32>, E>) -> Result<Vec<u32>, E> {
        let columns = self.columns();
        let start = columns.start.max(across.start).min(columns.end);
        let shown = start..columns.end.min(across.end).max(start);
        let skipped = host_len(start.saturating_sub(columns.start));
        let mut colors = vec![0; self.counts.len()];
        for (to, color) in colors.iter_mut().skip(skipped).zip(of(shown)?) {
            *to = color;
        }
        Ok(colors)
    }
}

/// 一つの塗りの、塗る画素の決め方。
#[derive(Debug, PartialEq, Eq)]
pub enum Cover {
    /// 長方形。
    Area(Area),
    /// 辺で囲んだ形。
    Shape(Shape),
    /// 一画素の太さの線。絵の行ごとの、塗る画素。
    Trace(Vec<Range<u32>>),
}

impl Cover {
    /// 一画素の標本の数。
    #[must_use]
    pub const fn full(&self) -> u32 {
        match self {
            Cover::Area(area) => area.full(),
            Cover::Shape(shape) => shape.full(),
            Cover::Trace(_) => 1,
        }
    }

    /// 高さ `height` の絵の、塗る画素のありうる行。
    ///
    /// # 契約
    /// - 後: 塗る画素のある行を全て含む、`height` より小さい行 @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdipdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn lines(&self, height: u32) -> Range<u32> {
        match self {
            Cover::Area(area) => area.down.pixels(height),
            Cover::Shape(shape) => shape.lines(height),
            Cover::Trace(_) => 0..height,
        }
    }

    /// 行 `line` の塗り。
    ///
    /// # 契約
    /// - 後: 塗る標本のある画素を全て含む並び。塗る標本の無い行では空 @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdipdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn strip(&self, line: Line) -> Strip {
        let Line { y, width } = line;
        match self {
            Cover::Area(area) => {
                let down = area.down.count(y);
                let columns = if down == 0 { 0..0 } else { area.across.pixels(width) };
                Strip { first: columns.start, counts: columns.map(|x| area.across.count(x).wrapping_mul(down)).collect() }
            }
            Cover::Shape(shape) => shape.strip(line),
            Cover::Trace(rows) => {
                let columns = rows.get(host_len(y)).cloned().absent(Absent::PastEnd, 0..0);
                Strip { first: columns.start, counts: columns.map(|_| 1).collect() }
            }
        }
    }
}
