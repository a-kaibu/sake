//! 標本の像: 画素ごとに横 6・縦 5 の標本を持つ字形の像と、太字の合成、三色ごとの濃さ。
//!
//! 一つの行の一つの画素の標本は 6 ビットの [`Six`] に、左の標本を下のビットにして持つ。濃さは、色ごとに 2 標本ずつ
//! ずらした横 6 標本の窓で数え、縦の 5 行を 4・9・10・9・4 で重み付けして 0 から 6 に丸める。

use super::scan::Span;
use crate::win::division::{ceil_div, floor_div};

/// 横の標本の数。
pub(super) const ACROSS: i64 = 6;
/// 縦の標本の数。
pub(super) const DOWN: i64 = 5;
/// 画素の縦の標本の重み。
const WEIGHTS: [u32; 5] = [4, 9, 10, 9, 4];
/// 濃さの最大。
pub(in crate::win::gdi32::text) const FULL: u8 = 6;

/// 一つの行の一つの画素の横 6 標本 (左が下のビット)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Six(u8);

impl Six {
    /// 全ての標本。
    const ALL: Six = Six(0b11_1111);

    /// 列 `start` から `end` の前 (画素の左の標本から数え、0 から 6) の標本を灯したもの。
    ///
    /// # 契約
    /// - 後: `start` 以上 `end` 未満の標本だけが灯る (範囲の外の番号は 0 から 6 へ切る) @kani(gdi_six_span)
    ///
    /// 篩型で絞らない: 番号は切ってから使う
    #[flux_rs::spec(fn(i64, i64) -> Six)]
    pub(super) const fn span(start: i64, end: i64) -> Six {
        /// 左から `n` 個の標本。
        ///
        /// # 契約
        /// - 後: 左から `n` 個 (0 から 6 へ切る) が灯ったビット @kani(gdi_six_span)
        ///
        /// 篩型で絞らない: 番号は切ってから使う
        #[flux_rs::spec(fn(i64) -> u8)]
        const fn left(n: i64) -> u8 {
            match n {
                i64::MIN..=0 => 0,
                1 => 0b1,
                2 => 0b11,
                3 => 0b111,
                4 => 0b1111,
                5 => 0b1_1111,
                6.. => Six::ALL.0,
            }
        }
        Six(left(end) & !left(start))
    }

    /// 両方の標本。
    ///
    /// # 契約
    /// - 後: どちらかで灯る標本
    pub(super) const fn or(self, other: Six) -> Six {
        Six(self.0 | other.0)
    }

    /// 灯る標本があるか。
    ///
    /// # 契約
    /// - 後: 一つも灯っていなければ真
    pub(super) const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl Six {
    /// 太字の横の合成: この画素の標本に、左の画素の標本 `behind` を重ねる。
    ///
    /// # 契約
    /// - 後: この画素と左の画素のうち灯りのあるものが二つ以上なら画素の全ての標本、そうでなければ重ねた標本 @test(the_bold_cells_smear_and_fill)
    ///
    /// 篩型で絞らない: 標本はどの値でも (重ねるだけ)
    #[flux_rs::spec(fn(Six, &[Six]) -> Six)]
    fn smeared(self, behind: &[Six]) -> Six {
        let mut lit = behind.iter().chain([&self]).filter(|cell| !cell.is_empty());
        match (lit.next(), lit.next()) {
            (Some(_), Some(_)) => Six::ALL,
            (Some(only), None) => *only,
            (None, _) => Six::default(),
        }
    }

    /// 三色の窓の灯りの数: 赤は左へ 2 標本ずらした 6 標本、緑は画素の 6 標本、青は右へ 2 標本ずらした 6 標本。
    ///
    /// # 契約
    /// - 後: 左の画素 `before` と右の画素 `after` にまたがる窓の (赤, 緑, 青) の灯りの数 (0 から 6) @kani(gdi_six_windows)
    ///
    /// 篩型で絞らない: 標本はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(Six, Six, Six) -> [u32; 3])]
    pub(super) const fn windows(before: Six, now: Six, after: Six) -> [u32; 3] {
        let red = (before.0 >> 4).count_ones().wrapping_add((now.0 & 0b1111).count_ones());
        let blue = (now.0 >> 2).count_ones().wrapping_add((after.0 & 0b11).count_ones());
        [red, now.0.count_ones(), blue]
    }

    /// 左から 2 標本ずつの灯りの数を並べた、三進の 3 桁の番号。色の窓は 2 標本ずつずれるので、濃さはこの番号だけで決まる。
    ///
    /// # 契約
    /// - 後: 左の組の数 × 9 + 中の組の数 × 3 + 右の組の数 (0 から 26) @kani(gdi_six_pairs)
    ///
    /// 篩型で絞らない: 標本はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(Six) -> u32)]
    pub(super) const fn pairs(self) -> u32 {
        let middle = (self.0 & 0b1100).count_ones().wrapping_mul(3);
        (self.0 & 0b11).count_ones().wrapping_mul(9).wrapping_add(middle).wrapping_add((self.0 >> 4).count_ones())
    }

    /// 太字の縦の合成: この画素の標本と、下の行の標本 `under` のうち、番号 ([`Six::pairs`]) の大きい方。
    ///
    /// # 契約
    /// - 後: 番号の大きい方。片方がもう片方の標本を全て含めば、含む方と同じ番号になる @kani(gdi_six_raised)
    ///
    /// 篩型で絞らない: 標本はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Six, Six) -> Six)]
    pub(super) const fn raised(self, under: Six) -> Six {
        if self.pairs() < under.pairs() { under } else { self }
    }
}

/// 重みを付けた灯りの数 (0 から 216) の濃さ。
///
/// # 契約
/// - 後: (`sum` × 6 + 108) / 216 の切り捨て。6 を超えれば 6 @kani(gdi_coverage_level)
///
/// 篩型で絞らない: 数はどの値でも (割るだけ)
#[flux_rs::spec(fn(u32) -> u8)]
pub(super) const fn level(sum: u32) -> u8 {
    match sum.saturating_add(18).wrapping_div(36) {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6.. => FULL,
    }
}

/// 三色の濃さの組の写し: 灯りの数え方で生じる 123 組のうち、四つは近い組になり、五つは測った文字 (MS ゴシックの 932 の全ての文字の
/// 24 と 60 画素、23 から 200 画素の抜き取り) に現れない。
///
/// # 契約
/// - 拒む: 現れない五つの組は測っていないので `None`
/// - 後: (0, 1, 0) は (0, 0, 0)、(6, 5, 6) は (5, 5, 6)、(5, 4, 6) は (4, 4, 6)、(6, 4, 5) は (5, 4, 5)、他はそのまま @kani(gdi_folded_levels)
///
/// 篩型で絞らない: 濃さは比べるだけ
#[flux_rs::spec(fn([u8; 3]) -> Option<[u8; 3]>)]
pub(super) const fn folded(levels: Levels) -> Option<Levels> {
    let near = match levels {
        [0, 2, 1] | [1, 2, 0] | [1, 3, 1] | [2, 4, 2] | [5, 3, 5] => return None,
        [0, 1, 0] => [0, 0, 0],
        [6, 5, 6] => [5, 5, 6],
        [5, 4, 6] => [4, 4, 6],
        [6, 4, 5] => [5, 4, 5],
        [red, green, blue] => [red, green, blue],
    };
    Some(near)
}

/// 画素の三色の濃さ (赤, 緑, 青)。
pub(in crate::win::gdi32::text) type Levels = [u8; 3];

/// 標本の像: 画素の升目に切った標本の行 (上から)。画素の位置はペンと基線から数える (右と下が正)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Samples {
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
    ///
    /// 篩型で絞らない: 番号は割って写すだけ
    #[flux_rs::spec(fn(&[(i64, Vec<(i64, i64)>)], i64) -> Option<Samples>)]
    pub(super) fn of(rows: &[(i64, Vec<Span>)], spread: i64) -> Option<Samples> {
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
            let spans = rows.binary_search_by_key(&down(row), |(at, _)| *at).ok().and_then(|at| rows.get(at)).map_or(&[][..], |(_, spans)| spans);
            for column in left..right {
                let from = column.saturating_mul(ACROSS);
                let here = |span: &Span| Six::span(span.0.saturating_sub(from), span.1.saturating_sub(from));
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
    ///
    /// 篩型で絞らない: 数はどの値でも (くり返すだけ)
    #[flux_rs::spec(fn(Samples, usize, usize) -> Samples)]
    pub(super) fn bold(mut self, right: usize, up: usize) -> Samples {
        let mut cells = Vec::with_capacity(self.cells.len());
        for row in self.cells.chunks(self.width.max(1)) {
            for (at, cell) in row.iter().enumerate() {
                let behind = row.get(at.saturating_sub(right)..at).unwrap_or_default();
                cells.push(cell.smeared(behind));
            }
        }
        for _ in 0..up {
            let below = cells.get(self.width..).unwrap_or_default().to_vec();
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
    /// - 拒む: [`folded`] の拒む組があれば `None`
    /// - 後: 灯りのある画素ごとに、三色の窓の 5 行の数を [`WEIGHTS`] で重み付けして [`level`] に丸め、[`folded`] で写した濃さ @test(a_full_pixel_colors_its_neighbours)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Samples) -> Option<Image>)]
    pub(super) fn levels(&self) -> Option<Image> {
        let width = self.width.max(1);
        let mut levels = Vec::with_capacity(self.cells.len().div_ceil(WEIGHTS.len()));
        for rows in self.cells.chunks(width.saturating_mul(WEIGHTS.len())) {
            for at in 0..width {
                let mut sums = [0u32; 3];
                for (row, weight) in rows.chunks(width).zip(WEIGHTS) {
                    let cell = |at: Option<usize>| at.and_then(|at| row.get(at)).copied().unwrap_or_default();
                    let counts = Six::windows(cell(at.checked_sub(1)), cell(Some(at)), cell(at.checked_add(1)));
                    for (sum, count) in sums.iter_mut().zip(counts) {
                        *sum = sum.saturating_add(count.saturating_mul(weight));
                    }
                }
                levels.push(folded(sums.map(level))?);
            }
        }
        Some(Image { left: self.left, right: self.right, top: self.top, width: self.width, levels })
    }
}

/// 濃さの像: 画素ごとの三色の濃さ (行は上から)。画素の位置はペンと基線から数える (右と下が正)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::win::gdi32::text) struct Image {
    /// 左端の画素の列。
    left: i64,
    /// 右端の次の画素の列。
    right: i64,
    /// 上端の画素の行。
    top: i64,
    /// 一行の画素の数。
    width: usize,
    /// 画素ごとの濃さ。
    levels: Vec<Levels>,
}

impl Image {
    /// 像の左端と、右端の次の画素の列。
    ///
    /// # 契約
    /// - 後: 色の窓と太字の余白を含む像の範囲
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Image) -> (i64, i64))]
    pub(in crate::win::gdi32::text) const fn columns(&self) -> (i64, i64) {
        (self.left, self.right)
    }

    /// 灯る画素 ((列, 行), 濃さ) の並び。
    ///
    /// # 契約
    /// - 後: 三色のどれかの濃さが 0 でない画素を、上から左から順に @test(a_full_pixel_colors_its_neighbours)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Image) -> Vec<((i64, i64), [u8; 3])>)]
    pub(in crate::win::gdi32::text) fn lit(&self) -> Vec<((i64, i64), Levels)> {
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
