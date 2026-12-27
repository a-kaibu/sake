//! 一字の画素の計算: 濃さの重ね方、行と黒い箱、標本を画素の濃さに数える走査の後半、合成の太字と斜体、送り幅の丸め。
//!
//! 全て Windows 実機 (guest/gdipstr.golden・guest/gdipsynth.golden・guest/gdipink.golden・guest/gdiptail.golden) で測った。書体のファイルを読み、
//! 命令を実行し、輪郭を走査するのは `sake-gdi32` の `text`。

use core::ops::Range;

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_raster::division::{ceil_div, floor_div};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

include!(concat!(env!("OUT_DIR"), "/joined_table.rs"));

/// 濃さの標本の、一画素の縦と横の数。
pub const FINE: i32 = 4;
/// 三色の標本と、字の右の端の細かさの、一画素の横の数。
pub const ACROSS: i64 = 6;
/// 輪郭の点の位置の、1 画素を分ける数。
pub const POINT: i64 = 64;
/// 三色の形の hmtx の幅を画素に丸めるときに足す、画素の 1/[`POINT`] の数。半分の 32 より 2 大きい (Windows 実機、gdiptail.golden)。
const NUDGE: i64 = 34;
/// 合成する斜体の傾き (65536 分の 0x5700)。
const LEAN_SLOPE: i64 = 0x5700;

/// 三色の濃さの段の数 (0 から 6)。
const LEVELS: usize = 7;
/// 赤の窓の左への、青の窓の右へのずれの、標本の数。
const LEAN: i64 = 2;

/// 三色の形の、塗らない画素。
const NO_COLOR: Depth = Depth::Each([0; 3]);

/// 一画素の赤・緑・青の、6 の標本のうち塗る数。
pub type Levels = [u8; 3];

/// 一画素の濃さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 全て塗る。
    Whole,
    /// 16 の標本のうち塗る数。
    Of16(u8),
    /// 三色 (赤・緑・青) の、6 の標本のうち塗る数。
    Each(Levels),
}

impl Depth {
    /// 同じ並びの後の字の濃さ `next` を重ねた濃さ。
    ///
    /// # 契約
    /// - 後: 塗らない画素は重ねても変わらない。16 の標本は多い方。三色は色ごとに足して 6 で止め、[`JOINED`] の作れる組に替える @test(overlapping_letters_share_a_plate)
    fn over(self, next: Depth) -> Depth {
        match (self, next) {
            (Depth::Whole, _) | (_, Depth::Whole) => Depth::Whole,
            (Depth::Of16(one), Depth::Of16(other)) => Depth::Of16(one.max(other)),
            (Depth::Each(levels), Depth::Of16(_)) | (Depth::Of16(_), Depth::Each(levels)) => Depth::Each(levels),
            (Depth::Each(one), Depth::Each(other)) => {
                let mut at = 0_usize;
                for (one, other) in one.into_iter().zip(other) {
                    at = at.saturating_mul(LEVELS).saturating_add(usize::from(one.saturating_add(other)).min(LEVELS.saturating_sub(1)));
                }
                Depth::Each(JOINED.get(at).copied().absent(Absent::PastEnd, [0; 3]))
            }
        }
    }
}

/// 一字の黒い箱の一つの行の、画素の濃さ。塗らない画素も持つ (Windows は箱の全ての画素を読んで書き戻す)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 行 (下向き)。
    pub row: i64,
    /// 始めの列。
    pub left: i64,
    /// 画素ごとの濃さ。
    pub depths: Vec<Depth>,
}

impl Row {
    /// 塗るか塗らないかだけの行を、右の隣の画素にも重ねた行。
    ///
    /// # 契約
    /// - 後: 一画素長く、画素は元の画素か左の隣の画素が塗る画素なら塗る @test(a_bold_row_is_the_union_with_the_shifted_one) @test(sake::guests gdipsynth::the_default_host_matches_windows)
    #[must_use]
    pub fn struck(&self) -> Row {
        let blank = Depth::Of16(0);
        let shifted = std::iter::once(blank).chain(self.depths.iter().copied());
        let depths = self.depths.iter().copied().chain(std::iter::once(blank)).zip(shifted).map(|(here, left)| if here == blank { left } else { here }).collect();
        Row { row: self.row, left: self.left, depths }
    }

    /// 灯る点 `at` の一画素の行。
    #[must_use]
    pub fn dot(at: Point<i64>) -> Row {
        Row { row: at.y, left: at.x, depths: vec![Depth::Whole] }
    }

    /// 行の右の端の次の列。
    ///
    /// # 契約
    /// - 後: 始めの列に画素の数を足した列 @test(a_row_ends_after_its_pixels)
    #[must_use]
    pub fn right(&self) -> i64 {
        self.left.saturating_add_unsigned(len64(self.depths.len()))
    }

    /// 右に `by.x`、下に `by.y` 画素だけ動かした行。
    ///
    /// # 契約
    /// - 後: 行と始めの列に足し、濃さは変えない @test(a_row_ends_after_its_pixels)
    #[must_use]
    pub fn moved(&self, by: Point<i64>) -> Row {
        Row { row: self.row.saturating_add(by.y), left: self.left.saturating_add(by.x), depths: self.depths.clone() }
    }
}

/// 黒い箱の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Grid {
    /// 箱の左の列。
    left: i64,
    /// 箱の上の行 (下向き)。
    top: i64,
    /// 上からの行ごとの、左からの濃さ。
    depths: Vec<Vec<Depth>>,
}

impl Grid {
    /// 列 `columns` と行 (下向き) `rows` の、全て `blank` の箱。
    ///
    /// # 契約
    /// - 前: どちらの範囲も始まりが終わりを超えない
    /// - 拒む: 大き過ぎれば `None`
    /// - 後: 範囲の数だけの行と列 @test(a_box_holds_every_pixel)
    fn filled(columns: &Range<i64>, rows: &Range<i64>, blank: Depth) -> Option<Grid> {
        let count = |range: &Range<i64>| usize::try_from(range.end.checked_sub(range.start)?).ok();
        Some(Grid { left: columns.start, top: rows.start, depths: vec![vec![blank; count(columns)?]; count(rows)?] })
    }

    /// 行 `row`、列 `column` の濃さ。
    ///
    /// # 契約
    /// - 拒む: 箱の外なら `None`
    /// - 後: その画素の濃さの場所 @test(a_box_holds_every_pixel)
    #[flux_rs::spec(fn(&mut Self, i64, i64) -> Option<&mut Depth>)]
    fn at(&mut self, row: i64, column: i64) -> Option<&mut Depth> {
        let down = usize::try_from(row.checked_sub(self.top)?).ok()?;
        let across = usize::try_from(column.checked_sub(self.left)?).ok()?;
        self.depths.get_mut(down)?.get_mut(across)
    }

    /// 行の並び。
    ///
    /// # 契約
    /// - 後: 上から順の、箱の左から始まる行 @test(a_box_holds_every_pixel)
    fn rows(self) -> Vec<Row> {
        let mut rows = Vec::with_capacity(self.depths.len());
        for (row, depths) in (self.top..).zip(self.depths) {
            rows.push(Row { row, left: self.left, depths });
        }
        rows
    }
}

/// 一つの並びの字の行 `rows` を、全てを含む最も狭い箱に重ねた行。
///
/// # 契約
/// - 拒む: 大き過ぎれば `None`
/// - 後: 箱の全ての画素。塗る画素は前から順に [`Depth::over`] で重ね、残りは塗らない。行が無ければ空 @test(overlapping_letters_share_a_plate)
#[must_use]
pub fn plate(rows: &[Row]) -> Option<Vec<Row>> {
    let Some(first) = rows.first() else { return Some(Vec::new()) };
    let (mut left, mut right, mut top, mut bottom) = (first.left, first.left, first.row, first.row);
    for row in rows {
        left = left.min(row.left);
        right = right.max(row.right());
        top = top.min(row.row);
        bottom = bottom.max(row.row.saturating_add(1));
    }
    let mut grid = Grid::filled(&(left..right), &(top..bottom), Depth::Of16(0))?;
    for row in rows {
        for (column, depth) in (row.left..).zip(&row.depths) {
            let place = grid.at(row.row, column)?;
            *place = place.over(*depth);
        }
    }
    Some(grid.rows())
}

/// 標本の範囲 `covered` を含む画素の範囲。
///
/// # 契約
/// - 前: `samples` は 1 以上
/// - 後: どちらの端も標本の範囲を含む最も狭い画素の範囲 @kani(gdi_form_pixels) @test(a_pixel_range_is_the_narrowest_cover)
#[must_use]
pub fn pixels(covered: &Range<i64>, samples: i64) -> Range<i64> {
    floor_div(covered.start, samples)..ceil_div(covered.end, samples)
}

/// 上向きの標本の行 `row` の、下向きの番号。
const fn under(row: i64) -> i64 {
    row.saturating_neg().saturating_sub(1)
}

/// 上向きの行の範囲の、下向きの範囲。
const fn downward(rows: &Range<i64>) -> Range<i64> {
    rows.end.saturating_neg()..rows.start.saturating_neg()
}

/// 輪郭を走査した標本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    /// 黒い箱の標本の列。
    pub columns: Range<i64>,
    /// 黒い箱の標本の行 (上向き)。
    pub rows: Range<i64>,
    /// 灯る標本の行 (下から) と、その小さい順の列。どれも黒い箱の中。
    pub lit: Vec<(i64, Vec<i64>)>,
}

impl Raster {
    /// `bold` なら、右の隣の画素にも重ねた、一画素に一つの標本の走査の結果。
    ///
    /// # 契約
    /// - 後: 太字でなければそのまま。太字なら、行ごとの列は元の列と右の隣の列を一度ずつ小さい順に、箱の右の端は 1 広い @test(a_bold_raster_is_the_union_with_the_shifted_one) @test(sake::guests gdipsynth::the_default_host_matches_windows)
    #[must_use]
    pub fn emboldened(self, bold: bool) -> Raster {
        if !bold {
            return self;
        }
        let Raster { columns, rows, lit } = self;
        let lit = lit
            .into_iter()
            .map(|(row, columns)| {
                let mut both: Vec<i64> = columns.iter().flat_map(|column| [*column, column.saturating_add(1)]).collect();
                both.sort_unstable();
                both.dedup();
                (row, both)
            })
            .collect();
        Raster { columns: columns.start..columns.end.saturating_add(1), rows, lit }
    }

    /// 一画素に一つの標本の形。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎれば `None`
    /// - 後: 灯る標本の画素を全て塗る。行は下向きで上から @test(one_sample_a_pixel_paints_every_lit_sample) @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn whole_rows(&self) -> Option<Vec<Row>> {
        let mut grid = Grid::filled(&self.columns, &downward(&self.rows), Depth::Of16(0))?;
        for (row, lit) in &self.lit {
            for column in lit {
                *grid.at(under(*row), *column)? = Depth::Whole;
            }
        }
        Some(grid.rows())
    }

    /// 一画素に [`FINE`] × [`FINE`] の標本を数えた形。基準の点は、(0, 0) の画素の左上から画素の 1/[`FINE`] の `shift.x` と `shift.y` だけ右下。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎれば `None`
    /// - 後: 画素ごとの、塗る標本の数 @test(sixteen_samples_are_counted_in_their_pixels) @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn sixteenths(&self, shift: Point<i64>) -> Option<Vec<Row>> {
        let side = i64::from(FINE);
        let moved = |range: &Range<i64>, by: i64| pixels(&(range.start.saturating_add(by)..range.end.saturating_add(by)), side);
        let mut grid = Grid::filled(&moved(&self.columns, shift.x), &moved(&downward(&self.rows), shift.y), Depth::Of16(0))?;
        for (row, lit) in &self.lit {
            let row = floor_div(under(*row).saturating_add(shift.y), side);
            for column in lit {
                if let Some(Depth::Of16(count)) = grid.at(row, floor_div(column.saturating_add(shift.x), side)) {
                    *count = count.saturating_add(1);
                }
            }
        }
        Some(grid.rows())
    }

    /// 三色の形。横に [`ACROSS`]、縦に 1 の標本を、色ごとに [`LEAN`] ずつずらした窓で数える。基準の点は、(0, 0) の画素の左上から
    /// 画素の 1/[`ACROSS`] の `right` だけ右。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎれば `None`
    /// - 後: 赤は 2 標本左の、青は 2 標本右の窓の灯りの数 @test(three_colors_count_shifted_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn colored_rows(&self, right: i64) -> Option<Vec<Row>> {
        let (from, to) = (self.columns.start.saturating_add(right), self.columns.end.saturating_add(right));
        let columns = pixels(&(from.saturating_sub(LEAN)..to.saturating_add(LEAN)), ACROSS);
        let mut grid = Grid::filled(&columns, &downward(&self.rows), NO_COLOR)?;
        for (row, lit) in &self.lit {
            for column in lit {
                let at = column.saturating_add(right);
                for (color, back) in [LEAN, 0, LEAN.saturating_neg()].into_iter().enumerate() {
                    let Some(Depth::Each(levels)) = grid.at(under(*row), floor_div(at.saturating_add(back), ACROSS)) else { continue };
                    if let Some(level) = levels.get_mut(color) {
                        *level = level.saturating_add(1);
                    }
                }
            }
        }
        Some(grid.rows())
    }
}

/// 基線からの高さに傾きを掛けた長さだけ右へ動かした点。
///
/// # 契約
/// - 後: 横へ y × [`LEAN_SLOPE`] / 65536 の一番近い整数 (半分は大きい方) だけ動かす @test(a_leaned_point_moves_by_its_height) @test(sake::guests gdipsynth::the_default_host_matches_windows)
#[must_use]
pub fn leaned(point: Point<i64>) -> Point<i64> {
    let run = floor_div(point.y.saturating_mul(LEAN_SLOPE).saturating_add(0x8000), 0x1_0000);
    Point { x: point.x.saturating_add(run), y: point.y }
}

/// 埋め込みのビットマップの像の角。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    /// 基準の点から左の端。
    pub left: i8,
    /// 基準の線から上の端 (上が正)。
    pub top: i8,
}

/// 書体の単位の幅と、em の画素の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advance {
    /// hmtx の幅 (書体の単位)。
    pub units: u16,
    /// em の画素の数。
    pub ppem: u32,
    /// em の書体の単位の数。
    pub upm: u16,
}

impl Advance {
    /// 幅の、画素の 1/`parts` の数。
    ///
    /// # 契約
    /// - 前: `upm` は 0 でない
    /// - 後: 一番近い数、同じ近さなら大きい方 @test(an_advance_rounds_to_the_nearest_part) @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdipkana::the_default_host_matches_windows)
    #[must_use]
    pub fn parts(self, parts: i64) -> i64 {
        let upm = i64::from(self.upm);
        let doubled = i64::from(self.units).saturating_mul(i64::from(self.ppem)).saturating_mul(parts).saturating_mul(2);
        floor_div(doubled.saturating_add(upm), upm.saturating_mul(2))
    }

    /// 三色の形の、幅の画素の数。
    ///
    /// # 契約
    /// - 前: `upm` は 0 でない
    /// - 後: 画素の 1/64 の数に [`NUDGE`] を足した値の、下への切り捨て @test(a_colored_advance_rounds_up_from_thirty) @test(sake::guests gdipkana::the_default_host_matches_windows)
    #[must_use]
    pub fn colored(self) -> i64 {
        floor_div(self.parts(POINT).saturating_add(NUDGE), POINT)
    }
}

/// 画素の列の、画素の 1/[`POINT`] の位置。
///
/// # 契約
/// - 後: 列の 64 倍 @test(a_column_is_sixty_four_parts)
#[must_use]
pub const fn in_points(column: i64) -> i64 {
    column.saturating_mul(POINT)
}

/// 埋め込みのビットマップの、左上 (`left`, `top`) から右へ `dot.x`、下へ `dot.y` の点の、基準の点からの位置。
///
/// # 契約
/// - 後: 横は `left` + `dot.x`、縦は `dot.y` - `top` @test(a_bitmap_dot_is_placed_from_its_corner)
#[must_use]
pub fn placed(corner: Corner, dot: Point<u8>) -> Point<i64> {
    Point { x: i64::from(corner.left).saturating_add(i64::from(dot.x)), y: i64::from(dot.y).saturating_sub(i64::from(corner.top)) }
}

/// 書体の単位の座標 `units` に em の画素の数 `ppem` と 64 を掛けた値 (これを em の単位の数で割ると 1/64 画素の座標)。
///
/// # 契約
/// - 後: `units` × `ppem` × 64 @test(a_column_is_sixty_four_parts)
#[must_use]
pub fn scaled(units: i16, size: Advance) -> i64 {
    i64::from(units).saturating_mul(i64::from(size.ppem)).saturating_mul(POINT)
}
