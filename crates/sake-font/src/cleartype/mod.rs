//! システムのフォントの ClearType の描き方: 輪郭から画素ごとの三色の濃さまで。
//!
//! グリフの命令も埋め込みのビットマップも使わない大きさ (gasp が格子合わせ無しの縦横の平滑化を選ぶ) の規則で、
//! CI の Windows (guest/textsys.golden) の MS ゴシックの画素と一つも違わない:
//!
//! 1. 輪郭の点を em の画素の数へ拡大して 1/64 画素に丸め (半分は大きい方)、横を 6 倍・縦を 5 倍の標本の升目に置く。
//! 2. 標本の行ごとの灯りを走査変換で決める ([`scan`])。
//! 3. 太字は [`emboldening`] の大きさの分だけ小さく走査した像を、画素の単位で右と上へ重ねる ([`bits::Samples::bold`])。
//! 4. 三色の窓の数を濃さ 0 から 6 に丸め ([`bits::Samples::levels`])、文字の色と下の色を混ぜる ([`mix`])。

mod bits;
mod blend;
mod dropout;
mod scan;

pub use self::bits::{folded, FULL, Image, Levels};
pub use self::blend::mix;

use sake_num::{Absent, OrAbsent as _};
use super::ttf::OutlinePoint;
use sake_raster::division::{ceil_div, floor_div};
use self::bits::{ACROSS, DOWN, Samples};
pub use self::bits::Smear;
pub use self::dropout::Dropout;
pub use self::scan::{Midpoint, Over, Point, Scan, nearest};

/// 太字の合成の大きさ (画素): em の画素の数 `ppem` の (右へ重ねる画素, 縮めて上へ重ねる標本の行)。
///
/// # 契約
/// - 後: 縦は (20 `ppem` - 10) / 1000 の切り捨て、横はそれに 1 を足した値 @kani(gdi_emboldening)
#[must_use]
pub const fn emboldening(ppem: u32) -> (u32, u32) {
    let up = ppem.saturating_mul(20).saturating_sub(10).wrapping_div(1000);
    (up.saturating_add(1), up)
}

/// em の単位の座標 `units` を、em が `ppem` 画素の大きさの 1/64 画素にする。
///
/// # 契約
/// - 前: `upm` は 0 でない
/// - 後: 64 `units` `ppem` / `upm` に最も近い整数 (半分は大きい方) @test(the_coordinates_round_halves_up)
#[must_use]
pub fn placed(units: i16, ppem: u32, upm: u16) -> i64 {
    let upm = i64::from(upm);
    let doubled = i64::from(units).saturating_mul(i64::from(ppem)).saturating_mul(128);
    floor_div(doubled.saturating_add(upm), upm.saturating_mul(2))
}

/// em が `upm` 単位の面のグリフの輪郭 `contours` の、em が `ppem` 画素の大きさの濃さの像。`dropout` は走査する大きさの
/// 細い所の補い方を答える。
///
/// # 契約
/// - 拒む: 走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) か、走査する大きさの補い方を `dropout` が答えなければ `None`
/// - 後: 上の規則の濃さの像。灯りの無い輪郭は空の像。背景に入る列は、輪郭の点の 1/64 画素の範囲を含む画素の、左右の 1 画素外 (太字は右へ重ねる分も) まで @test(the_letters_match_the_measured_pixels)
pub fn image<D: Fn(u32) -> Option<Dropout>>(contours: &[Vec<OutlinePoint>], upm: u16, dropout: D, ppem: u32, bold: bool) -> Option<Image> {
    let (right, up) = if bold { emboldening(ppem) } else { (0, 0) };
    let size = ppem.checked_sub(up)?;
    let dropout = dropout(size)?;
    let mut scan = Scan::filling(dropout);
    let across = contours.iter().flatten().map(|point| placed(point.x, size, upm));
    let edges = across.clone().min().zip(across.max()).map(|(least, most)| (floor_div(least, 64).saturating_sub(1), ceil_div(most, 64).saturating_add(i64::from(right)).saturating_add(1)));
    for contour in contours {
        let place = |point: &OutlinePoint| Point {
            x: placed(point.x, size, upm).saturating_mul(ACROSS),
            y: placed(point.y, size, upm).saturating_mul(DOWN),
            on: point.on,
        };
        scan.contour(&contour.iter().map(place).collect::<Vec<Point>>())?;
    }
    let Some(samples) = Samples::of(&scan.spans(dropout)?, i64::from(right)) else { return Some(Image::default()) };
    let samples = if bold { samples.bold(bits::Smear { right: usize::try_from(right).ok()?, up: usize::try_from(up).ok()? }) } else { samples };
    let image = samples.levels();
    Some(match edges {
        Some((start, end)) => image.spanning(start..end),
        None => image,
    })
}

/// 1/64 画素の横の位置を、最も近い 1/6 画素の数にする (半分は大きい方)。
/// # 契約
/// - 後: 64 で割った 6 倍に最も近い整数 @test(a_sixth_is_the_nearest) @test(sake::guests tabtext::the_default_host_matches_windows)
#[must_use]
pub fn sixth(x: i64) -> i64 {
    floor_div(x.saturating_mul(ACROSS).saturating_add(32), 64)
}

/// 命令を実行した輪郭 `contours` (1/64 画素、y は上向き) の濃さの像。
///
/// # 契約
/// - 拒む: 走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: [`image`] と同じ標本の濃さの像。背景に入る列は輪郭の横の範囲を [`sixth`] で丸めた画素の左右 1 画素外 (太字は重ねる分も) まで @test(sake::guests shellglyphs::the_default_host_matches_windows) @test(sake::guests tabtext::the_default_host_matches_windows)
#[must_use]
pub fn fitted_image(contours: &[Vec<Point>], dropout: Dropout, smear: Option<Smear>) -> Option<Image> {
    let right = i64::try_from(smear.map(|smear| smear.right).absent(Absent::Omitted, 0)).ok()?;
    let mut scan = Scan::filling(dropout);
    let across = contours.iter().flatten().map(|point| point.x);
    let edges = across.clone().min().zip(across.max()).map(|(least, most)| {
        let (least, most) = (sixth(least), sixth(most));
        (floor_div(least, ACROSS).saturating_sub(1), ceil_div(most, ACROSS).saturating_add(1).saturating_add(right))
    });
    for contour in contours {
        let place = |point: &Point| Point { x: point.x.saturating_mul(ACROSS), y: point.y.saturating_mul(DOWN), on: point.on };
        scan.contour(&contour.iter().map(place).collect::<Vec<Point>>())?;
    }
    let Some(samples) = Samples::of(&scan.spans(dropout)?, right) else { return Some(Image::default()) };
    let image = match smear {
        Some(smear) => samples.bold(smear).levels(),
        None => samples.levels(),
    };
    Some(match edges {
        Some((start, end)) => image.spanning(start..end),
        None => image,
    })
}

/// 分数 `top` / `bottom` に最も近い整数 (半分は 0 から遠い方)。`bottom` は正。
fn outward(top: i64, bottom: i64) -> i64 {
    let size = floor_div(top.saturating_abs().saturating_mul(2).saturating_add(bottom), bottom.saturating_mul(2));
    size.saturating_mul(top.signum())
}

/// [`placed`] の、半分を 0 から遠い方へ丸める版 (対称なグリッドフィットの印の無い大きさの DirectWrite)。
fn placed_outward(units: i16, ppem: u32, upm: u16) -> i64 {
    outward(i64::from(units).saturating_mul(i64::from(ppem)).saturating_mul(64), i64::from(upm))
}

/// 斜体の模倣の傾きの分子。分母は [`SLANT_UNITS`]。
const SLANT: i64 = 87;
/// 斜体の模倣の傾きの分母。
const SLANT_UNITS: i64 = 256;

/// 輪郭を置く書体: em の単位の数と、斜体の模倣をするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Em {
    /// em の単位の数。0 でない。
    pub upm: u16,
    /// 斜体を模倣して、上の点ほど右へずらすか。
    pub oblique: bool,
}

impl From<u16> for Em {
    fn from(upm: u16) -> Em {
        Em { upm, oblique: false }
    }
}

impl Em {
    /// 輪郭の点を、em が `ppem` 画素の大きさの 1/64 画素 (y は上向き) に置く。斜体の模倣は、点の横を丸めた後に、
    /// 高さの 87 / 256 を同じように丸めて足す (CI の Windows の guest/d2doblique.golden で測った)。
    fn spot(self, point: OutlinePoint, ppem: u32) -> (i64, i64) {
        let x = placed_outward(point.x, ppem, self.upm);
        let lean = if self.oblique {
            let high = i64::from(point.y).saturating_mul(SLANT).saturating_mul(i64::from(ppem)).saturating_mul(64);
            outward(high, i64::from(self.upm).saturating_mul(SLANT_UNITS))
        } else {
            0
        };
        (x.saturating_add(lean), placed_outward(point.y, ppem, self.upm))
    }
}

/// 標本を取る所のずれ (64 分の 1 画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offset {
    /// 右へ。
    pub right: i64,
    /// 下へ。
    pub down: i64,
}

/// em が `upm` 単位の面のグリフの輪郭 `contours` の、em が `ppem` 画素の DirectWrite の NATURAL_SYMMETRIC の濃さの像。
/// `shift` は原点の画素からのずれ (右へ 1/6 画素の数、下へ 1/5 画素の数)。
///
/// 対称なグリッドフィットの印が無く、対称な滑らかさの印がある大きさの、CI の Windows の画素 (guest/d2dtextbig.golden) で測った:
/// 座標は半分を 0 から遠い方へ丸め、二つの制御点の間の点は小さい方へ丸める ([`Midpoint::Downward`])。
///
/// # 契約
/// - 拒む: 走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: 上の 1、2 の手順の標本の像の、画素ごとの三色の 0 から 255 の濃さ。灯りの無い輪郭は空の像 @test(the_alphas_match_the_measured_texture)
#[must_use]
pub fn coverage(contours: &[Vec<OutlinePoint>], em: impl Into<Em>, dropout: Dropout, ppem: u32, offset: Offset) -> Option<Image> {
    Some(Samples::of(&spans(contours, em.into(), dropout, ppem, offset)?, 0).map_or_default(|samples| samples.alphas()))
}

/// [`coverage`] の、行ごとの三色の窓の数を `tone` で直す版 (中間の ClearType の強さ)。
///
/// # 契約
/// - 拒む: [`coverage`] の拒むもの
/// - 後: [`bits::Samples::toned`] の濃さ。灯りの無い輪郭は空の像 @test(sake::guests d2dlevelmid::the_default_host_matches_windows)
#[must_use]
pub fn toned_coverage<F: Fn([u32; 3]) -> [u32; 3]>(contours: &[Vec<OutlinePoint>], em: impl Into<Em>, dropout: Dropout, ppem: u32, offset: Offset, tone: F) -> Option<Image> {
    Some(Samples::of(&spans(contours, em.into(), dropout, ppem, offset)?, 0).map_or_default(|samples| samples.toned(tone)))
}

/// [`coverage`] の、行ごとの灯りの範囲。
fn spans(contours: &[Vec<OutlinePoint>], em: Em, dropout: Dropout, ppem: u32, Offset { right, down }: Offset) -> Option<Vec<(i64, Vec<scan::Span>)>> {
    let mut scan = Scan::rounding(Midpoint::Downward);
    for contour in contours {
        let place = |point: &OutlinePoint| {
            let (x, y) = em.spot(*point, ppem);
            let x = x.saturating_mul(ACROSS).saturating_add(right.saturating_mul(64));
            Point { x, y: y.saturating_mul(DOWN).saturating_sub(down.saturating_mul(64)), on: point.on }
        };
        scan.contour(&contour.iter().map(place).collect::<Vec<Point>>())?;
    }
    scan.spans(dropout)
}

/// 灰色の滑らかさの一画素の標本の横と縦の数。
pub const GRAY: i64 = 4;

/// em が `upm` 単位の面のグリフの輪郭 `contours` の、em が `ppem` 画素の、横 4・縦 4 の標本の灯りの数 (1 から 16) と画素 (列, 下向きの行)。
/// `shift` は原点の画素からのずれ (右と下へ 1/4 画素の数)。座標の丸めは [`coverage`] と同じ。
///
/// Direct2D の灰色の文字の滑らかさで、CI の Windows の画素 (guest/d2dgray.golden) で測った。
///
/// # 契約
/// - 拒む: 走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: 灯りのある画素ごとの標本の数 @test(sake::guests d2dgray::the_default_host_matches_windows)
#[must_use]
pub fn gray(contours: &[Vec<OutlinePoint>], em: impl Into<Em>, ppem: u32, Offset { right, down }: Offset) -> Option<Vec<((i64, i64), u8)>> {
    let em = em.into();
    let mut scan = Scan::rounding(Midpoint::Downward);
    for contour in contours {
        let place = |point: &OutlinePoint| {
            let (x, y) = em.spot(*point, ppem);
            let x = x.saturating_mul(GRAY).saturating_add(right.saturating_mul(64));
            Point { x, y: y.saturating_mul(GRAY).saturating_sub(down.saturating_mul(64)), on: point.on }
        };
        scan.contour(&contour.iter().map(place).collect::<Vec<Point>>())?;
    }
    let mut samples = Vec::new();
    for (row, spans) in scan.spans(Dropout::Off)? {
        let down = row.checked_neg()?.checked_sub(1)?;
        for column in spans.into_iter().flat_map(|(start, end)| start..end) {
            samples.push((floor_div(down, GRAY), floor_div(column, GRAY), column, down));
        }
    }
    // 範囲は重なることがあるので、同じ標本は一度だけ数える。
    samples.sort_unstable();
    samples.dedup();
    let mut lit: Vec<((i64, i64), u8)> = Vec::new();
    for (row, column, _, _) in samples {
        match lit.last_mut() {
            Some((at, count)) if *at == (column, row) => *count = count.saturating_add(1),
            _ => lit.push(((column, row), 1)),
        }
    }
    Some(lit)
}

/// em が `upm` 単位の面のグリフの輪郭 `contours` の、em が `ppem` 画素の、平滑化せずに描く画素の (列, 下向きの行)。座標の丸めは [`coverage`] と同じ。
///
/// Direct2D の二値の文字の滑らかさで、CI の Windows の画素 (guest/d2dgray.golden) で測った。
///
/// # 契約
/// - 拒む: [`solid`] の拒むもの
/// - 後: 丸めた座標の [`solid`] @test(sake::guests d2dgray::the_default_host_matches_windows)
#[must_use]
pub fn aliased(contours: &[Vec<OutlinePoint>], em: impl Into<Em>, ppem: u32) -> Option<Vec<(i64, i64)>> {
    let em = em.into();
    let place = |point: &OutlinePoint| {
        let (x, y) = em.spot(*point, ppem);
        Point { x, y, on: point.on }
    };
    let placed: Vec<Vec<Point>> = contours.iter().map(|contour| contour.iter().map(place).collect()).collect();
    solid(&placed, Dropout::Off)
}

/// 1/64 画素の点の輪郭 `contours` を、平滑化せずに描く画素の (列, 行)。行は基線のすぐ下を 0 として下向き。
///
/// # 契約
/// - 拒む: 走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: 画素の真ん中が輪郭の中にある画素と、`dropout` の補う画素。重なりは一度とは限らない @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
#[must_use]
pub fn solid(contours: &[Vec<Point>], dropout: Dropout) -> Option<Vec<(i64, i64)>> {
    let mut scan = Scan::default();
    for contour in contours {
        scan.contour(contour)?;
    }
    let mut lit = Vec::new();
    for (row, spans) in scan.spans(dropout)? {
        let down = row.checked_neg()?.checked_sub(1)?;
        lit.extend(spans.into_iter().flat_map(|(start, end)| start..end).map(|column| (column, down)));
    }
    Some(lit)
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
