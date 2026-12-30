//! GDI+ の描く一字の形: 書体のファイルのグリフから、画素ごとの濃さまで。
//!
//! CI の Windows (guest/gdipstr.golden) で測った形の作り方は四つある。白黒 ([`Sized::solid`]) と濃さ ([`Sized::fine`]) は、命令を実行した輪郭を
//! 一画素に 1 か 4 × 4 の標本で走査し、命令を実行しない白黒 ([`Sized::bare`]) は細い所も補わない。三色 ([`Sized::colored`]) は、命令を実行した輪郭を横に 6 の標本で走査する。

use sake_font::bytecode::Ppem;
use sake_font::cleartype::{self, Dropout, Point};
use crate::glyphform::raster;
use sake_font::strike::{Dots, StrikeError};
use sake_font::sysface::{Face, FontFile, Hinted};
use crate::letters::{self, Advance, Corner, Raster};
use sake_geom::Point as Spot;
use sake_num::{Absent, OrAbsent as _};

pub use crate::letters::{ACROSS, Depth, FINE, POINT, Row, plate};

/// 画面の DC とウィンドウと、機械の書体。
pub trait Screen: crate::clipping::Table {
    /// 機械の書体のファイル。
    fn system_fonts(&self) -> &[FontFile];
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

/// 埋め込みのビットマップの像 `dots` の、灯る点を全て含む最も狭い箱の行。
///
/// # 契約
/// - 拒む: 大き過ぎれば `None`
/// - 後: 灯る点だけを塗り、箱の残りは塗らない。灯る点が無ければ空 @test(sake::guests gdipink::the_default_host_matches_windows)
fn dotted(dots: &Dots) -> Option<Vec<Row>> {
    let mut rows = Vec::new();
    for y in 0..dots.height {
        for x in 0..dots.width {
            if dots.lit(sake_font::strike::Dot { x, y }) {
                let corner = Corner { left: dots.left, top: dots.top };
                rows.push(Row::dot(letters::placed(corner, Spot { x, y })));
            }
        }
    }
    plate(&rows)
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
    #[must_use]
    pub fn bare(&self, glyph: u16) -> Option<Vec<Row>> {
        let mut contours = Vec::new();
        for contour in self.file.contours(self.face, glyph)? {
            let size = Advance { units: 0, ppem: self.ppem, upm: self.face.upm };
            let place = |units: i16| cleartype::nearest(letters::scaled(units, size), sake_font::cleartype::Over(i64::from(self.face.upm)));
            contours.push(contour.iter().map(|point| leaned(self.slanted, Point { x: place(point.x), y: place(point.y), on: point.on })).collect());
        }
        if contours.is_empty() { Some(Vec::new()) } else { raster(&contours, sake_geom::Size { width: 1, height: 1 }, Dropout::Off)?.emboldened(self.bold).whole_rows() }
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
    fn plain(&self, glyph: u16, parts: i64) -> Option<i64> {
        Some(self.advance(glyph)?.parts(parts))
    }

    /// グリフ `glyph` の hmtx の幅と、この大きさ。
    fn advance(&self, glyph: u16) -> Option<Advance> {
        let units = *self.face.advances.get(usize::from(glyph)).or(self.face.advances.last())?;
        Some(Advance { units, ppem: self.ppem, upm: self.face.upm })
    }

    /// グリフ `glyph` の送り幅。`outline` は命令を実行した輪郭で、埋め込みのビットマップの像の他に形が無ければ `None`、`plain` は画素に丸めた hmtx の幅。
    ///
    /// Windows 実機 (gdipkana.golden): MS PGothic の仮名の 7 から 26 画素と、LTSH の表を消した同じ書体。
    ///
    /// # 契約
    /// - 拒む: 書体の命令の表か送り幅か像を読めなければ `None`
    /// - 後: LTSH の決める大きさからは `plain`。その下と、LTSH の無い書体では、像の送り幅、像が無ければ命令の決めた幅、
    ///   命令も無ければ `plain` @test(sake::guests gdipkana::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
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
    fn mounted(&self, glyph: u16, dots: &Dots) -> Option<Stamp> {
        let mut rows = dotted(dots)?;
        if self.bold {
            rows = rows.iter().map(Row::struck).collect();
        }
        let right = rows.first().map(Row::right).absent(Absent::Empty, 0);
        Some(Stamp { step: self.step(glyph, (None, self.plain(glyph, 1)?))?, edge: letters::in_points(right), near: letters::in_points(rows.first().map(|row| row.left).absent(Absent::Empty, 0)), rows })
    }

    /// グリフ `glyph` の白黒の形。
    ///
    /// # 契約
    /// - 拒む: グリフの像も命令も読めないか、走査できないか、輪郭があるのに一つの画素も灯らなければ `None`
    /// - 後: 埋め込みのビットマップか、命令を実行した輪郭の形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn solid(&self, glyph: u16) -> Option<Stamp> {
        if let Some(dots) = self.strike(glyph).ok()?.filter(|_| !self.slanted) {
            return self.mounted(glyph, &dots);
        }
        let hinted = self.outline(glyph)?;
        let rows = match drawn(&hinted, sake_geom::Size { width: 1, height: 1 }).ok()? {
            Some(raster) => raster.emboldened(self.bold).whole_rows()?,
            None => Vec::new(),
        };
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
    #[must_use]
    pub fn fine(&self, glyph: u16, at: sake_geom::Point<i64>) -> Option<Vec<Row>> {
        sixteenths(&self.outline(glyph)?, at)
    }

    /// グリフ `glyph` の、命令の決めた送り幅で並べる 16 の標本の形。基準の点は [`Sized::fine`] と同じ。
    ///
    /// # 契約
    /// - 拒む: 命令を実行した輪郭が無いか、走査できなければ `None`
    /// - 後: 埋め込みのビットマップがある大きさでも輪郭の形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn gray(&self, glyph: u16, at: sake_geom::Point<i64>) -> Option<Stamp> {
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
    #[must_use]
    pub fn colored(&self, glyph: u16, right: i64) -> Option<Stamp> {
        let hinted = self.outline(glyph)?;
        let plain = self.advance(glyph)?.colored();
        let step = self.step(glyph, (Some(&hinted), plain))?;
        let Some(raster) = drawn(&hinted, sake_geom::Size { width: ACROSS, height: 1 }).ok()? else { return Some(Stamp { step, edge: 0, near: 0, rows: Vec::new() }) };
        Some(Stamp { step, edge: edge(&hinted), near: near(&hinted), rows: raster.colored_rows(right)? })
    }
}

/// 命令を実行した輪郭 `hinted` の、一画素に (横, 縦) `samples` の標本。
fn drawn(hinted: &Hinted, samples: sake_geom::Size<i64>) -> Result<Option<Raster>, Unreadable> {
    if hinted.contours.is_empty() { Ok(None) } else { raster(&hinted.contours, samples, hinted.dropout).map(Some).ok_or(Unreadable) }
}

/// 命令を実行した輪郭 `hinted` の 16 の標本の形。基準の点は、(0, 0) の画素の左上から画素の 1/[`FINE`] の `right` と `down` だけ右下。
///
/// # 契約
/// - 拒む: [`sampled`] の拒む輪郭なら `None`
/// - 後: 画素ごとの、塗る標本の数 @test(sake::guests gdipstr::the_default_host_matches_windows)
fn sixteenths(hinted: &Hinted, sake_geom::Point { x: right, y: down }: sake_geom::Point<i64>) -> Option<Vec<Row>> {
    let side = i64::from(FINE);
    let Some(raster) = drawn(hinted, sake_geom::Size { width: side, height: side }).ok()? else { return Some(Vec::new()) };
    raster.sixteenths(Spot { x: right, y: down })
}

/// 命令を実行した輪郭 `hinted` の右の端の、画素の 1/64 の数。
///
/// # 契約
/// - 後: 最も右の点の位置。輪郭が無ければ 0 @test(sake::guests gdippace::the_default_host_matches_windows)
fn edge(hinted: &Hinted) -> i64 {
    hinted.contours.iter().flatten().map(|point| point.x).max().absent(Absent::Empty, 0)
}

/// 命令を実行した輪郭 `hinted` の左の端の、画素の 1/64 の数。
///
/// # 契約
/// - 後: 最も左の点の位置。輪郭が無ければ 0 @test(sake::guests gdippace::the_default_host_matches_windows)
fn near(hinted: &Hinted) -> i64 {
    hinted.contours.iter().flatten().map(|point| point.x).min().absent(Absent::Empty, 0)
}

/// `slanted` なら、合成する斜体の分だけ右へ動かした点。
///
/// # 契約
/// - 後: 斜体でなければそのまま。斜体なら [`letters::leaned`] の横 @test(sake::guests gdipsynth::the_default_host_matches_windows)
fn leaned(slanted: bool, point: Point) -> Point {
    if !slanted {
        return point;
    }
    let moved = letters::leaned(Spot { x: point.x, y: point.y });
    Point { x: moved.x, y: moved.y, on: point.on }
}

#[cfg(test)]
mod tests;
