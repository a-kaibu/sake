//! GDI+ の描く一字の形: 書体のファイルのグリフから、画素ごとの濃さまで。
//!
//! CI の Windows (guest/gdipstr.golden) で測った形の作り方は四つある。白黒 ([`Sized::solid`]) と濃さ ([`Sized::fine`]) は、命令を実行した輪郭を
//! 一画素に 1 か 4 × 4 の標本で走査し、命令を実行しない白黒 ([`Sized::bare`]) は細い所も補わない。三色 ([`Sized::colored`]) は、命令を実行した輪郭を横に 6 の標本で走査する。

use super::bytecode::Ppem;
use super::cleartype::{self, Dropout, Levels, Point};
use super::glyphform::{Raster, pixels, raster};
use super::strike::{Dots, StrikeError};
use super::sysface::{Face, FontFile, Hinted};
use sake::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake::win::division::{floor_div};

include!(concat!(env!("OUT_DIR"), "/joined_table.rs"));

/// 濃さの標本の、一画素の縦と横の数。
pub const FINE: i32 = 4;
/// 三色の標本と、字の右の端の細かさの、一画素の横の数。
pub const ACROSS: i64 = 6;
/// 輪郭の点の位置の、1 画素を分ける数。
pub const POINT: i64 = 64;
/// 三色の形の hmtx の幅を画素に丸めるときに足す、画素の 1/[`POINT`] の数。半分の 32 より 2 大きい (Windows 実機、gdiptail.golden)。
const NUDGE: i64 = 34;

/// 三色の濃さの段の数 (0 から 6)。
const LEVELS: usize = 7;
/// 赤の窓の左への、青の窓の右へのずれの、標本の数。
const LEAN: i64 = 2;

/// 三色の形の、塗らない画素。
const NO_COLOR: Depth = Depth::Each([0; 3]);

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
                Depth::Each(JOINED.get(at).copied().unwrap_or([0; 3]))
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
    fn struck(&self) -> Row {
        let blank = Depth::Of16(0);
        let shifted = std::iter::once(blank).chain(self.depths.iter().copied());
        let depths = self.depths.iter().copied().chain(std::iter::once(blank)).zip(shifted).map(|(here, left)| if here == blank { left } else { here }).collect();
        Row { row: self.row, left: self.left, depths }
    }

    /// 右に `right`、下に `down` 画素だけ動かした行。
    #[must_use]
    pub fn moved(&self, right: i64, down: i64) -> Row {
        Row { row: self.row.saturating_add(down), left: self.left.saturating_add(right), depths: self.depths.clone() }
    }
}

/// 画素の境に置く字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// 送り幅の画素の数。命令の決めた幅か、埋め込みのビットマップなら画素に丸めた hmtx の幅。
    pub step: i32,
    /// 塗る所の右の端の、画素の 1/[`POINT`] の数。塗る所が無ければ 0。
    pub edge: i64,
    /// 塗る所の左の端の、画素の 1/[`POINT`] の数。塗る所が無ければ 0。
    pub near: i64,
    /// 基準の点を (0, 0) の画素の左上に置いた形。
    pub rows: Vec<Row>,
}

/// 書体のファイルの一つの面の、em が `ppem` 画素の大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Sized<'a> {
    /// ファイル。
    pub file: &'a FontFile,
    /// 面。
    pub face: &'a Face,
    /// em の画素の数。
    pub ppem: u32,
    /// 太字を合成するか。
    pub bold: bool,
    /// 斜体を合成するか。
    pub slanted: bool,
}

/// 書体のファイルの読めない字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Unreadable;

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
    ///
    /// 篩型で絞らない: 範囲はどの値でも (引くのは止める)
    fn filled(columns: (i64, i64), rows: (i64, i64), blank: Depth) -> Option<Grid> {
        let count = |(from, to): (i64, i64)| usize::try_from(to.checked_sub(from)?).ok();
        Some(Grid { left: columns.0, top: rows.0, depths: vec![vec![blank; count(columns)?]; count(rows)?] })
    }

    /// 行 `row`、列 `column` の濃さ。
    ///
    /// # 契約
    /// - 拒む: 箱の外なら `None`
    /// - 後: その画素の濃さの場所 @test(a_box_holds_every_pixel)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (箱の外は `None`)
    #[flux_rs::spec(fn(&mut Self, i64, i64) -> Option<&mut Depth>)]
    fn at(&mut self, row: i64, column: i64) -> Option<&mut Depth> {
        let down = usize::try_from(row.checked_sub(self.top)?).ok()?;
        let across = usize::try_from(column.checked_sub(self.left)?).ok()?;
        self.depths.get_mut(down)?.get_mut(across)
    }

    /// 箱の全ての行。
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

/// 埋め込みのビットマップの像 `dots` の、灯る点を全て含む最も狭い箱の行。
///
/// # 契約
/// - 拒む: 大き過ぎれば `None`
/// - 後: 灯る点だけを塗り、箱の残りは塗らない。灯る点が無ければ空 @test(sake::guests gdipink::the_default_host_matches_windows)
///
/// 篩型で絞らない: 像はどの大きさでも
fn dotted(dots: &Dots) -> Option<Vec<Row>> {
    let mut rows = Vec::new();
    for y in 0..dots.height {
        for x in 0..dots.width {
            if dots.lit(sake_font::strike::Dot { x, y }) {
                let row = i64::from(y).saturating_sub(i64::from(dots.top));
                rows.push(Row { row, left: i64::from(dots.left).saturating_add(i64::from(x)), depths: vec![Depth::Whole] });
            }
        }
    }
    plate(&rows)
}

/// 一つの並びの字の行 `rows` を、全てを含む最も狭い箱に重ねた行。
///
/// # 契約
/// - 拒む: 大き過ぎれば `None`
/// - 後: 箱の全ての画素。塗る画素は前から順に [`Depth::over`] で重ね、残りは塗らない。行が無ければ空 @test(overlapping_letters_share_a_plate)
///
/// 篩型で絞らない: 位置はどの値でも (引くのは止める)
#[must_use]
pub fn plate(rows: &[Row]) -> Option<Vec<Row>> {
    let Some(first) = rows.first() else { return Some(Vec::new()) };
    let (mut left, mut right, mut top, mut bottom) = (first.left, first.left, first.row, first.row);
    for row in rows {
        left = left.min(row.left);
        right = right.max(row.left.saturating_add_unsigned(len64(row.depths.len())));
        top = top.min(row.row);
        bottom = bottom.max(row.row.saturating_add(1));
    }
    let mut grid = Grid::filled((left, right), (top, bottom), Depth::Of16(0))?;
    for row in rows {
        for (column, depth) in (row.left..).zip(&row.depths) {
            let place = grid.at(row.row, column)?;
            *place = place.over(*depth);
        }
    }
    Some(grid.rows())
}

impl Sized<'_> {
    /// 縦と横の em の画素の数。
    const fn square(&self) -> Ppem {
        Ppem { wide: self.ppem, tall: self.ppem }
    }

    /// グリフ `glyph` の、埋め込みのビットマップの像。
    ///
    /// # 契約
    /// - 拒む: グリフの像があるのに読めなければ [`Unreadable`]
    /// - 後: その大きさのビットマップか、グリフの像が無ければ `None` @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn strike(&self, glyph: u16) -> Result<Option<Dots>, Unreadable> {
        let Some(strikes) = self.face.bitmaps.and_then(|index| self.file.strikes.get(index)) else { return Ok(None) };
        match strikes.dots(self.ppem, glyph) {
            Ok(dots) => Ok(Some(dots)),
            Err(StrikeError::NoStrike | StrikeError::NoGlyph) => Ok(None),
            Err(StrikeError::Unreadable) => Err(Unreadable),
        }
    }

    /// この大きさで、書体が灰色のなめらかさを断るか。
    ///
    /// # 契約
    /// - 後: gasp がその大きさに GASP_DOGRAY を付けなければ真。gasp が決めなければ偽 @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn stays_solid(&self) -> bool {
        self.face.grays(self.ppem) == Some(false)
    }

    /// グリフ `glyph` の、命令を実行しない輪郭の白黒の形。基準の点は (0, 0) の画素の左上。
    ///
    /// # 契約
    /// - 拒む: グリフの輪郭を読めないか走査できなければ `None`
    /// - 後: 点を 1/64 画素の一番近い位置 (同じ近さなら 0 から遠い方) に丸め、真ん中が輪郭の中にある画素だけを塗る。細い所は補わない @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn bare(&self, glyph: u16) -> Option<Vec<Row>> {
        let mut contours = Vec::new();
        for contour in self.file.contours(self.face, glyph)? {
            let place = |units: i16| cleartype::nearest(i64::from(units).saturating_mul(i64::from(self.ppem)).saturating_mul(64), sake_font::cleartype::Over(i64::from(self.face.upm)));
            contours.push(contour.iter().map(|point| leaned(self.slanted, Point { x: place(point.x), y: place(point.y), on: point.on })).collect());
        }
        if contours.is_empty() { Some(Vec::new()) } else { whole_rows(Some(raster(&contours, (1, 1), Dropout::Off).map(|raster| emboldened(self.bold, raster))?)) }
    }

    /// グリフ `glyph` の、命令を実行して、斜体なら傾けた輪郭。
    fn outline(&self, glyph: u16) -> Option<Hinted> {
        let mut hinted = self.file.hinted(self.face, glyph, self.square())?;
        for point in hinted.contours.iter_mut().flatten() {
            *point = leaned(self.slanted, *point);
        }
        Some(hinted)
    }

    /// グリフ `glyph` の hmtx の幅の、画素の 1/`parts` の数。
    ///
    /// # 契約
    /// - 拒む: 面に送り幅が無ければ `None`
    /// - 後: 一番近い数、同じ近さなら大きい方。表より後ろのグリフは最後の幅 @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdipkana::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn plain(&self, glyph: u16, parts: i64) -> Option<i64> {
        let units = self.face.advances.get(usize::from(glyph)).or(self.face.advances.last())?;
        let upm = i64::from(self.face.upm);
        let doubled = i64::from(*units).saturating_mul(i64::from(self.ppem)).saturating_mul(parts).saturating_mul(2);
        Some(floor_div(doubled.saturating_add(upm), upm.saturating_mul(2)))
    }

    /// グリフ `glyph` の送り幅。`outline` は命令を実行した輪郭で、埋め込みのビットマップの像の他に形が無ければ `None`、`plain` は画素に丸めた hmtx の幅。
    ///
    /// Windows 実機 (gdipkana.golden): MS PGothic の仮名の 7 から 26 画素と、LTSH の表を消した同じ書体。
    ///
    /// # 契約
    /// - 拒む: 書体の命令の表か送り幅か像を読めなければ `None`
    /// - 後: LTSH の決める大きさからは `plain`。その下と、LTSH の無い書体では、像の送り幅、像が無ければ命令の決めた幅、
    ///   命令も無ければ `plain` @test(sake::guests gdipkana::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn step(&self, glyph: u16, (outline, plain): (Option<&Hinted>, i64)) -> Option<i32> {
        if self.file.linear_from(self.face, glyph).is_some_and(|from| self.ppem >= u32::from(from)) {
            return i32::try_from(plain).ok();
        }
        if let Some(dots) = self.strike(glyph).ok()? {
            return Some(i32::from(dots.advance));
        }
        match outline {
            Some(outline) if self.file.is_instructed(self.face)? => Some(outline.advance),
            Some(_) | None => i32::try_from(plain).ok(),
        }
    }

    /// グリフ `glyph` の、埋め込みのビットマップの像が `dots` の形。
    ///
    /// # 契約
    /// - 拒む: 面に送り幅が無いか、[`dotted`] の拒む像なら `None`
    /// - 後: 像の灯った点の形と、[`Sized::step`] の送り幅 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn mounted(&self, glyph: u16, dots: &Dots) -> Option<Stamp> {
        let mut rows = dotted(dots)?;
        if self.bold {
            rows = rows.iter().map(Row::struck).collect();
        }
        let right = rows.first().map_or(0, |row| row.left.saturating_add_unsigned(len64(row.depths.len())));
        Some(Stamp { step: self.step(glyph, (None, self.plain(glyph, 1)?))?, edge: right.saturating_mul(POINT), near: rows.first().map(|row| row.left).absent(Absent::Empty, 0).saturating_mul(POINT), rows })
    }

    /// グリフ `glyph` の白黒の形。
    ///
    /// # 契約
    /// - 拒む: グリフの像も命令も読めないか、走査できないか、輪郭があるのに一つの画素も灯らなければ `None`
    /// - 後: 埋め込みのビットマップか、命令を実行した輪郭の形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn solid(&self, glyph: u16) -> Option<Stamp> {
        if let Some(dots) = self.strike(glyph).ok()?.filter(|_| !self.slanted) {
            return self.mounted(glyph, &dots);
        }
        let hinted = self.outline(glyph)?;
        let rows = whole_rows(drawn(&hinted, (1, 1)).ok()?.map(|raster| emboldened(self.bold, raster)))?;
        if rows.is_empty() && !hinted.contours.is_empty() {
            return None;
        }
        Some(Stamp { step: self.step(glyph, (Some(&hinted), self.plain(glyph, 1)?))?, edge: edge(&hinted), near: near(&hinted), rows })
    }

    /// グリフ `glyph` の 16 の標本の形。基準の点は、(0, 0) の画素の左上から画素の 1/[`FINE`] の `right` と `down` だけ右下。
    ///
    /// # 契約
    /// - 拒む: 命令を実行した輪郭が無ければ `None`
    /// - 後: [`sixteenths`] の行 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (溢れは止める)
    #[must_use]
    pub fn fine(&self, glyph: u16, at: (i64, i64)) -> Option<Vec<Row>> {
        sixteenths(&self.outline(glyph)?, at)
    }

    /// グリフ `glyph` の、命令の決めた送り幅で並べる 16 の標本の形。基準の点は [`Sized::fine`] と同じ。
    ///
    /// # 契約
    /// - 拒む: 命令を実行した輪郭が無いか、走査できなければ `None`
    /// - 後: 埋め込みのビットマップがある大きさでも輪郭の形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn gray(&self, glyph: u16, at: (i64, i64)) -> Option<Stamp> {
        let hinted = self.outline(glyph)?;
        Some(Stamp { step: self.step(glyph, (Some(&hinted), self.plain(glyph, 1)?))?, edge: edge(&hinted), near: near(&hinted), rows: sixteenths(&hinted, at)? })
    }

    /// この大きさの埋め込みのビットマップがあるか。
    ///
    /// # 契約
    /// - 後: 縦横がこの大きさの白黒の見出しがあれば真 @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn has_strike(&self) -> bool {
        self.face.has_strike(self.ppem)
    }

    /// グリフ `glyph` の三色の形。基準の点は、(0, 0) の画素の左上から画素の 1/[`ACROSS`] の `right` だけ右。
    ///
    /// # 契約
    /// - 拒む: グリフを読めないか、走査できなければ `None`
    /// - 後: 命令を実行した輪郭の、画素の横に [`ACROSS`]、縦に 1 の標本を、
    ///   色ごとに 2 つずつずらした窓で数えた形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (溢れは止める)
    #[must_use]
    pub fn colored(&self, glyph: u16, right: i64) -> Option<Stamp> {
        let hinted = self.outline(glyph)?;
        let plain = floor_div(self.plain(glyph, POINT)?.saturating_add(NUDGE), POINT);
        let step = self.step(glyph, (Some(&hinted), plain))?;
        let Some(raster) = drawn(&hinted, (ACROSS, 1)).ok()? else { return Some(Stamp { step, edge: 0, near: 0, rows: Vec::new() }) };
        let (from, to) = raster.columns;
        let (from, to) = (from.saturating_add(right), to.saturating_add(right));
        let columns = pixels((from.saturating_sub(LEAN), to.saturating_add(LEAN)), ACROSS);
        let mut grid = Grid::filled(columns, downward(raster.rows), NO_COLOR)?;
        for (row, lit) in &raster.lit {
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
        Some(Stamp { step, edge: edge(&hinted), near: near(&hinted), rows: grid.rows() })
    }
}

/// `bold` なら、右の隣の画素にも重ねた、一画素に一つの標本の走査の結果。
///
/// # 契約
/// - 後: 太字でなければそのまま。太字なら、行ごとの列は元の列と右の隣の列を一度ずつ小さい順に、箱の右の端は 1 広い @test(a_bold_raster_is_the_union_with_the_shifted_one) @test(sake::guests gdipsynth::the_default_host_matches_windows)
///
/// 篩型で絞らない: 標本はどの値でも (溢れは止める)
fn emboldened(bold: bool, raster: Raster) -> Raster {
    if !bold {
        return raster;
    }
    let Raster { columns: (from, to), rows, lit } = raster;
    let lit = lit
        .into_iter()
        .map(|(row, columns)| {
            let mut both: Vec<i64> = columns.iter().flat_map(|column| [*column, column.saturating_add(1)]).collect();
            both.sort_unstable();
            both.dedup();
            (row, both)
        })
        .collect();
    Raster { columns: (from, to.saturating_add(1)), rows, lit }
}

/// 合成する斜体の傾き (65536 分の 0x5700)。
const LEAN_SLOPE: i64 = 0x5700;

/// `slanted` なら、基線からの高さに傾きを掛けた長さだけ右へ動かした点。
///
/// # 契約
/// - 後: 斜体でなければそのまま。斜体なら横へ y × [`LEAN_SLOPE`] / 65536 の一番近い整数 (半分は大きい方) だけ動かす @test(a_leaned_point_moves_by_its_height) @test(sake::guests gdipsynth::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (溢れは止める)
fn leaned(slanted: bool, point: Point) -> Point {
    if !slanted {
        return point;
    }
    let run = floor_div(point.y.saturating_mul(LEAN_SLOPE).saturating_add(0x8000), 0x1_0000);
    Point { x: point.x.saturating_add(run), y: point.y, on: point.on }
}

/// 上向きの標本の行 `row` の、下向きの番号。
const fn under(row: i64) -> i64 {
    row.saturating_neg().saturating_sub(1)
}

/// 上向きの行の範囲 [始まり, 終わり) の、下向きの範囲。
const fn downward((from, to): (i64, i64)) -> (i64, i64) {
    (to.saturating_neg(), from.saturating_neg())
}

/// 命令を実行した輪郭 `hinted` の、一画素に (横, 縦) `samples` の標本。
fn drawn(hinted: &Hinted, samples: (i64, i64)) -> Result<Option<Raster>, Unreadable> {
    if hinted.contours.is_empty() { Ok(None) } else { raster(&hinted.contours, samples, hinted.dropout).map(Some).ok_or(Unreadable) }
}

/// 命令を実行した輪郭 `hinted` の 16 の標本の形。基準の点は、(0, 0) の画素の左上から画素の 1/[`FINE`] の `right` と `down` だけ右下。
///
/// # 契約
/// - 拒む: [`sampled`] の拒む輪郭なら `None`
/// - 後: 画素ごとの、塗る標本の数 @test(sake::guests gdipstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (溢れは止める)
fn sixteenths(hinted: &Hinted, (right, down): (i64, i64)) -> Option<Vec<Row>> {
    let side = i64::from(FINE);
    let Some(raster) = drawn(hinted, (side, side)).ok()? else { return Some(Vec::new()) };
    let moved = |(from, to): (i64, i64), by: i64| pixels((from.saturating_add(by), to.saturating_add(by)), side);
    let mut grid = Grid::filled(moved(raster.columns, right), moved(downward(raster.rows), down), Depth::Of16(0))?;
    for (row, lit) in &raster.lit {
        let row = floor_div(under(*row).saturating_add(down), side);
        for column in lit {
            if let Some(Depth::Of16(count)) = grid.at(row, floor_div(column.saturating_add(right), side)) {
                *count = count.saturating_add(1);
            }
        }
    }
    Some(grid.rows())
}

/// 命令を実行した輪郭 `hinted` の右の端の、画素の 1/64 の数。
///
/// # 契約
/// - 後: 最も右の点の位置。輪郭が無ければ 0 @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点は書体の値でどの値でも
fn edge(hinted: &Hinted) -> i64 {
    hinted.contours.iter().flatten().map(|point| point.x).max().unwrap_or(0)
}

/// 命令を実行した輪郭 `hinted` の左の端の、画素の 1/64 の数。
///
/// # 契約
/// - 後: 最も左の点の位置。輪郭が無ければ 0 @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点は書体の値でどの値でも
fn near(hinted: &Hinted) -> i64 {
    hinted.contours.iter().flatten().map(|point| point.x).min().absent(Absent::Empty, 0)
}

/// 一画素に一つの標本 `raster` の形。
///
/// # 契約
/// - 拒む: 大き過ぎれば `None`
/// - 後: 灯る標本の画素を全て塗る。標本が無ければ空 @test(sake::guests gdipstr::the_default_host_matches_windows)
fn whole_rows(raster: Option<Raster>) -> Option<Vec<Row>> {
    let Some(raster) = raster else { return Some(Vec::new()) };
    let mut grid = Grid::filled(raster.columns, downward(raster.rows), Depth::Of16(0))?;
    for (row, lit) in &raster.lit {
        for column in lit {
            *grid.at(under(*row), *column)? = Depth::Whole;
        }
    }
    Some(grid.rows())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_bold_row_is_the_union_with_the_shifted_one(lit in proptest::collection::vec(any::<bool>(), 0..40), left in -9i64..9) {
            let depth = |on: &bool| if *on { Depth::Whole } else { Depth::Of16(0) };
            let row = Row { row: 3, left, depths: lit.iter().map(depth).collect() };
            let struck = row.struck();
            prop_assert_eq!((struck.row, struck.left, struck.depths.len()), (3, left, lit.len().saturating_add(1)));
            for (at, painted) in struck.depths.iter().enumerate() {
                let here = lit.get(at).is_some_and(|on| *on);
                let before = at.checked_sub(1).and_then(|at| lit.get(at)).is_some_and(|on| *on);
                prop_assert_eq!(*painted, depth(&(here || before)));
            }
        }

        #[test]
        fn a_bold_raster_is_the_union_with_the_shifted_one(columns in proptest::collection::btree_set(-20i64..20, 0..12)) {
            let lit: Vec<i64> = columns.iter().copied().collect();
            let raster = || Raster { columns: (-20, 20), rows: (0, 1), lit: vec![(0, lit.clone())] };
            prop_assert_eq!(emboldened(false, raster()), raster());
            let both: Vec<i64> = columns.iter().flat_map(|column| [*column, column.saturating_add(1)]).collect::<sake_ordered::BTreeSet<i64>>().into_iter().collect();
            prop_assert_eq!(emboldened(true, raster()), Raster { columns: (-20, 21), rows: (0, 1), lit: vec![(0, both)] });
        }
    }

    proptest! {
        #[test]
        fn a_leaned_point_moves_by_its_height(x in -100_000i64..100_000, y in -100_000i64..100_000, on in any::<bool>()) {
            let point = Point { x, y, on };
            prop_assert_eq!(leaned(false, point), point);
            let moved = leaned(true, point);
            prop_assert_eq!((moved.y, moved.on), (y, on));
            // 動かす長さは y の 0x5700 / 65536 倍の、半画素 (1/64 の半分) 以内。
            let off = moved.x.saturating_sub(x).saturating_mul(0x1_0000).saturating_sub(y.saturating_mul(LEAN_SLOPE));
            prop_assert!(off > -0x8000 && off <= 0x8000, "{off}");
        }
    }

    #[test]
    fn a_box_holds_every_pixel() {
        let blank = Depth::Of16(0);
        let mut grid = Grid::filled((-1, 2), (3, 5), blank).unwrap();
        *grid.at(4, 1).unwrap() = Depth::Whole;
        for (row, column) in [(2, 0), (5, 0), (3, -2), (3, 2)] {
            assert_eq!(grid.at(row, column), None);
        }
        assert_eq!(grid.rows(), vec![Row { row: 3, left: -1, depths: vec![blank; 3] }, Row { row: 4, left: -1, depths: vec![blank, blank, Depth::Whole] }]);
        assert_eq!(Grid::filled((2, 1), (0, 1), blank), None);
    }

    #[test]
    fn overlapping_letters_share_a_plate() {
        let row = |row: i64, left: i64, depths: &[Depth]| Row { row, left, depths: depths.to_vec() };
        let blank = Depth::Of16(0);
        assert_eq!(plate(&[]), Some(Vec::new()));
        // 濃さは多い方で、離れた字の間も箱に入る。
        let joined = plate(&[row(0, 0, &[Depth::Of16(3), Depth::Of16(9)]), row(1, 1, &[Depth::Of16(5), Depth::Whole])]).unwrap();
        assert_eq!(joined, vec![row(0, 0, &[Depth::Of16(3), Depth::Of16(9), blank]), row(1, 0, &[blank, Depth::Of16(5), Depth::Whole])]);
        // 三色 (guest/gdipink.golden の前に測った、足した組と Windows の組)。
        for (sum, shown) in [([0, 0, 4], [0, 1, 3]), ([0, 2, 6], [1, 3, 5]), ([6, 2, 0], [5, 3, 1]), ([6, 4, 1], [6, 4, 2]), ([3, 3, 6], [3, 3, 5]), ([2, 4, 6], [2, 4, 6])] {
            let halves = sum.map(|level: u8| level.div_ceil(2));
            let rest = sum.map(|level: u8| level / 2);
            assert_eq!(plate(&[row(0, 0, &[Depth::Each(halves)]), row(0, 0, &[Depth::Each(rest)])]), Some(vec![row(0, 0, &[Depth::Each(shown)])]), "{sum:?}");
        }
        assert_eq!(Depth::Each([4, 5, 6]).over(Depth::Each([6, 6, 6])), Depth::Each([6; 3]));
    }
}
