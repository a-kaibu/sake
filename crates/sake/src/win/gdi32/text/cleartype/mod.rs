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
mod scan;

pub(super) use self::bits::{folded, FULL, Image, Levels};
pub(super) use self::blend::mix;

use super::ttf::OutlinePoint;
use crate::win::division::{ceil_div, floor_div};
use self::bits::{ACROSS, DOWN, Samples};
pub(super) use self::scan::{Dropout, Point, Scan, nearest};

/// 太字の合成の大きさ (画素): em の画素の数 `ppem` の (右へ重ねる画素, 縮めて上へ重ねる標本の行)。
///
/// # 契約
/// - 後: 縦は (20 `ppem` - 10) / 1000 の切り捨て、横はそれに 1 を足した値 @kani(gdi_emboldening)
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは止める)
#[flux_rs::spec(fn(u32) -> (u32, u32))]
pub(super) const fn emboldening(ppem: u32) -> (u32, u32) {
    let up = ppem.saturating_mul(20).saturating_sub(10).wrapping_div(1000);
    (up.saturating_add(1), up)
}

/// em の単位の座標 `units` を、em が `ppem` 画素の大きさの 1/64 画素にする。
///
/// # 契約
/// - 前: `upm` は 0 でない
/// - 後: 64 `units` `ppem` / `upm` に最も近い整数 (半分は大きい方) @test(the_coordinates_round_halves_up)
///
/// 篩型で絞らない: 座標はどの値でも (掛けて割るだけ)
#[flux_rs::spec(fn(i16, u32, u16) -> i64)]
pub(super) fn placed(units: i16, ppem: u32, upm: u16) -> i64 {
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
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは止める)
#[flux_rs::spec(fn<D>(&[Vec<OutlinePoint>], u16, D, u32, bool) -> Option<Image>)]
pub(super) fn image<D: Fn(u32) -> Option<Dropout>>(contours: &[Vec<OutlinePoint>], upm: u16, dropout: D, ppem: u32, bold: bool) -> Option<Image> {
    let (right, up) = if bold { emboldening(ppem) } else { (0, 0) };
    let size = ppem.checked_sub(up)?;
    let mut scan = Scan::default();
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
    let Some(samples) = Samples::of(&scan.spans(dropout(size)?)?, i64::from(right)) else { return Some(Image::default()) };
    let samples = if bold { samples.bold(usize::try_from(right).ok()?, usize::try_from(up).ok()?) } else { samples };
    let image = samples.levels();
    Some(match edges {
        Some((start, end)) => image.spanning(start, end),
        None => image,
    })
}

/// 1/64 画素の点の輪郭 `contours` を、平滑化せずに描く画素の (列, 行)。行は基線のすぐ下を 0 として下向き。
///
/// # 契約
/// - 拒む: 走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: 画素の真ん中が輪郭の中にある画素と、`dropout` の補う画素。重なりは一度とは限らない @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 点はどの値でも (溢れは断る)
#[flux_rs::spec(fn(&[Vec<Point>], Dropout) -> Option<Vec<(i64, i64)>>)]
pub(super) fn solid(contours: &[Vec<Point>], dropout: Dropout) -> Option<Vec<(i64, i64)>> {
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
