//! 標本の像: 画素ごとに横 6・縦 5 の標本を持つ字形の像と、太字の合成、三色ごとの濃さ。
//!
//! 一つの行の一つの画素の標本は 6 ビットの [`Six`] に、左の標本を下のビットにして持つ。濃さは、色ごとに 2 標本ずつ
//! ずらした横 6 標本の窓で数え、縦の 5 行を 4・9・10・9・4 で重み付けして 0 から 6 に丸める。

use core::ops::Range;
use sake_num::{Absent, OrAbsent as _};
use super::scan::Span;
use sake_raster::division::{ceil_div, floor_div};
mod six;
pub use six::Six;
mod shades;
pub use shades::{level, folded};

/// 横の標本の数。
pub const ACROSS: i64 = 6;
/// 縦の標本の数。
pub const DOWN: i64 = 5;
/// 画素の縦の標本の重み。
const WEIGHTS: [u32; 5] = [4, 9, 10, 9, 4];
/// 濃さの最大。
pub const FULL: u8 = 6;

/// 画素の三色の濃さ (赤, 緑, 青)。
pub type Levels = [u8; 3];

/// 太らせる標本の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Smear {
    /// 右へ。
    pub right: usize,
    /// 上へ。
    pub up: usize,
}

/// 標本の像: 画素の升目に切った標本の行 (上から)。画素の位置はペンと基線から数える (右と下が正)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samples {
    /// 左端の画素の列。
    left: i64,
    /// 右端の次の画素の列。
    right: i64,
    /// 上端の画素の行。
    top: i64,
    /// 一行の画素の数。
    width: usize,
    /// 標本の行 (画素の行ごとに 5 行)、行の中は左から。
    cells: Vec<Six>,
}

impl Samples {
    /// 行ごとの灯りの範囲 (行は上向き、0 は基線のすぐ上) の像。灯りの外に、太字の `spread` 画素と色の窓の 1 画素の余白を持つ。
    ///
    /// # 契約
    /// - 前: `rows` は行の番号の順
    /// - 拒む: 灯りが無ければ `None`
    /// - 後: 範囲の標本だけが灯る像 @test(the_samples_keep_every_lit_column)
    pub fn of(rows: &[(i64, Vec<Span>)], spread: i64) -> Option<Samples> {
        let mut spans = rows.iter().flat_map(|(_, spans)| spans);
        let first = *spans.next()?;
        let mut ends = first;
        for span in spans {
            ends = (ends.0.min(span.0), ends.1.max(span.1));
        }
        let mut lit = Vec::new();
        for (row, spans) in rows {
            if !spans.is_empty() {
                lit.push(*row);
            }
        }
        let left = floor_div(ends.0, ACROSS).saturating_sub(1);
        let right = ceil_div(ends.1, ACROSS).saturating_add(spread).saturating_add(1);
        // 上向きの行 k は、上から数えると -1 - k。
        let down = |row: i64| row.saturating_neg().saturating_sub(1);
        let top = floor_div(down(*lit.last()?), DOWN).saturating_sub(1);
        let bottom = floor_div(down(*lit.first()?), DOWN).saturating_add(1);
        let mut cells = Vec::new();
        for row in top.saturating_mul(DOWN)..bottom.saturating_mul(DOWN) {
            let spans = rows.binary_search_by_key(&down(row), |(at, _)| *at).ok().and_then(|at| rows.get(at)).map(|(_, spans)| spans.as_slice()).absent(Absent::PastEnd, &[]);
            for column in left..right {
                let from = column.saturating_mul(ACROSS);
                let here = |span: &Span| Six::span(span.0.saturating_sub(from)..span.1.saturating_sub(from));
                cells.push(spans.iter().map(here).fold(Six::default(), Six::or));
            }
        }
        Some(Samples { left, right, top, width: usize::try_from(right.saturating_sub(left)).ok()?, cells })
    }

    /// 太字の合成: 横に `right` 画素重ねてから、縦に `up` 標本の行だけ上へ重ねる。
    ///
    /// # 契約
    /// - 前: 像は右に `right` 画素、上に `up` 標本の余白を持つ
    /// - 後: 画素ごとに左の `right` 個の画素の標本を重ねた ([`Six::smeared`]) 後、`up` 回、行ごとに下の行を重ねた
    ///   ([`Six::raised`]) @test(the_bold_cells_smear_and_fill) @test(the_bold_rows_take_the_larger_number)
    pub fn bold(mut self, Smear { right, up }: Smear) -> Samples {
        let mut cells = Vec::with_capacity(self.cells.len());
        for row in self.cells.chunks(self.width.max(1)) {
            for (at, cell) in row.iter().enumerate() {
                let behind = row.get(at.saturating_sub(right)..at).absent_default(Absent::PastEnd);
                cells.push(cell.smeared(behind));
            }
        }
        for _ in 0..up {
            let below = cells.get(self.width..).absent_default(Absent::PastEnd).to_vec();
            for (cell, under) in cells.iter_mut().zip(below) {
                *cell = cell.raised(under);
            }
        }
        self.cells = cells;
        self
    }

    /// 画素ごとの三色の濃さ。
    ///
    /// # 契約
    /// - 後: 灯りのある画素ごとに、三色の窓の 5 行の数を [`WEIGHTS`] で重み付けして [`level`] に丸め、[`folded`] で写した濃さ @test(a_full_pixel_colors_its_neighbours)
    pub fn levels(&self) -> Image {
        self.shaded(|counts| counts, |sums| folded(sums.map(level)))
    }

    /// 画素ごとの三色の、0 から 255 の濃さ (DirectWrite の NATURAL_SYMMETRIC の濃さの表)。
    ///
    /// # 契約
    /// - 後: 三色の窓の 5 行の数を [`WEIGHTS`] で重み付けした和 (満点は 216) に 255 / 216 を掛けて丸めた濃さ @test(a_full_pixel_colors_its_neighbours)
    pub fn alphas(&self) -> Image {
        self.shaded(|counts| counts, |sums| {
            sums.map(|sum| {
                let [alpha, ..] = (sum.saturating_mul(510).saturating_add(216) / 432).min(255).to_le_bytes();
                alpha
            })
        })
    }

    /// 画素ごとの三色の、0 から 255 の濃さで、行ごとの三色の窓の数を `tone` で 0 から 255 にしてから重み付けするもの (中間の ClearType の強さ)。
    ///
    /// # 契約
    /// - 後: 行の `tone` の値を [`WEIGHTS`] で重み付けした和の 6 / 255 の切り捨て (216 段) を、255 / 216 を掛けて丸めた濃さ @test(toned_full_rows_match_the_alphas)
    pub fn toned<F: Fn([u32; 3]) -> [u32; 3]>(&self, tone: F) -> Image {
        self.shaded(tone, |sums| {
            sums.map(|sum| {
                let steps = sum.saturating_mul(6) / 255;
                let [alpha, ..] = (steps.saturating_mul(255).saturating_add(108) / 216).min(255).to_le_bytes();
                alpha
            })
        })
    }

    /// 画素ごとに、三色の窓の 5 行の数を `tone` で直した重み付きの和を `shade` で濃さにした像。
    fn shaded<T: Fn([u32; 3]) -> [u32; 3], F: Fn([u32; 3]) -> Levels>(&self, tone: T, shade: F) -> Image {
        let width = self.width.max(1);
        let mut levels = Vec::with_capacity(self.cells.len().div_ceil(WEIGHTS.len()));
        for rows in self.cells.chunks(width.saturating_mul(WEIGHTS.len())) {
            for at in 0..width {
                let mut sums = [0u32; 3];
                for (row, weight) in rows.chunks(width).zip(WEIGHTS) {
                    let cell = |at: Option<usize>| at.and_then(|at| row.get(at)).copied().absent_default(Absent::PastEnd);
                    let counts = tone(Six::windows(cell(at.checked_sub(1)), cell(Some(at)), cell(at.checked_add(1))));
                    for (sum, count) in sums.iter_mut().zip(counts) {
                        *sum = sum.saturating_add(count.saturating_mul(weight));
                    }
                }
                levels.push(shade(sums));
            }
        }
        Image { left: self.left, start: self.left, end: self.right, top: self.top, width: self.width, levels }
    }
}

/// 濃さの像: 画素ごとの三色の濃さ (行は上から)。画素の位置はペンと基線から数える (右と下が正)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    /// 左端の画素の列。
    left: i64,
    /// 背景に入る初めの列。
    start: i64,
    /// 背景に入る終わりの列の次。
    end: i64,
    /// 上端の画素の行。
    top: i64,
    /// 一行の画素の数。
    width: usize,
    /// 画素ごとの濃さ。
    levels: Vec<Levels>,
}

impl Image {
    /// 背景に入る列の範囲 (左端と、右端の次の列)。
    ///
    /// # 契約
    /// - 後: 色の窓と太字の余白を含む範囲 @test(a_full_pixel_colors_its_neighbours)
    #[must_use]
    pub const fn columns(&self) -> (i64, i64) {
        (self.start, self.end)
    }

    /// 背景に入る列の範囲を `start` から `end` の前までにした像。
    ///
    /// # 契約
    /// - 後: 列の範囲だけが違う像 @test(sake::guests textpace::the_default_host_matches_windows)
    #[must_use]
    pub const fn spanning(mut self, Range { start, end }: Range<i64>) -> Image {
        self.start = start;
        self.end = end;
        self
    }

    /// 灯る画素 ((列, 行), 濃さ) の並び。
    ///
    /// # 契約
    /// - 後: 三色のどれかの濃さが 0 でない画素を、上から左から順に @test(a_full_pixel_colors_its_neighbours)
    #[must_use]
    pub fn lit(&self) -> Vec<((i64, i64), Levels)> {
        let mut out = Vec::new();
        for (row, levels) in (self.top..).zip(self.levels.chunks(self.width.max(1))) {
            for (column, levels) in (self.left..).zip(levels) {
                if *levels != [0; 3] {
                    out.push(((column, row), *levels));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
