//! 長方形と楕円の縁の線の、決まった形の輪郭。線を太らせる計算を使わずに作る (guest/d2dstroke.golden の frame.* と ring.* の行)。

use super::cover::Edges;
use super::figure::{Contour, Outline, Piece, Point, fitting, ordered, rounded};
use super::rail::Join;
use crate::real::{Double, Real};

#[cfg(kani)]
mod proofs;

/// 2 の平方根。長方形の角の尖りの長さ。
const DIAGONAL: Double = Double::from_bits(0x3FF6_A09E_667F_3BCD);

/// 点 `start` から点 `rest` を順に通って、閉じた輪郭。
///
/// # 契約
/// - 後: 直線だけの閉じた輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 2], &[[Real; 2]]) -> Contour)]
fn ribbon(start: Point, rest: &[Point]) -> Contour {
    Contour { start, pieces: rest.iter().copied().map(Piece::Line).collect(), marks: Vec::new(), closed: true, filled: true }
}

/// 長方形の輪郭。
///
/// # 契約
/// - 後: 左上から時計回りの、閉じた三つの線 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
#[flux_rs::spec(fn([Real; 4]) -> Contour)]
fn plate([left, top, right, bottom]: Edges) -> Contour {
    ribbon([left, top], &[[right, top], [right, bottom], [left, bottom]])
}

/// 尖った角の、太さ `width` の線で長方形 `rect` の縁を引く長方形の並び。
///
/// # 契約
/// - 後: 線が長方形の幅か高さより太ければ、外の縁の長方形が一つ。他は、角の四つと辺の四つの長方形 @kani(d2d_frame_tiles) @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 4], Real) -> Vec<[Real; 4]>)]
#[must_use]
pub fn tiles(rect: Edges, width: Real) -> Vec<Edges> {
    let ([left, top, right, bottom], width) = (ordered(rect), width.abs());
    let half = width * Real::HALF;
    let tile = |[left, top, right, bottom]: Edges| [left, top, right.larger(left), bottom.larger(top)];
    if (right - left).below(width) || (bottom - top).below(width) {
        return vec![tile([left - half, top - half, right + half, bottom + half])];
    }
    let columns = [[left - half, left + half], [left + half, right - half], [right - half, right + half]];
    let [first, middle, last] = [[top - half, top + half], [top + half, bottom - half], [bottom - half, bottom + half]];
    let [near, _, far] = columns;
    let row = |[above, below]: Point| move |[left, right]: Point| tile([left, above, right, below]);
    columns.map(row(first)).into_iter().chain([near, far].map(row(middle))).chain(columns.map(row(last))).collect()
}

/// 長方形の並び `tiles` を塗る輪郭。
///
/// # 契約
/// - 後: 長方形ごとの、直線だけの閉じた輪郭。`winding` は塗り方 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
#[flux_rs::spec(fn(Vec<[Real; 4]>, bool) -> Outline)]
pub fn paved(tiles: Vec<Edges>, winding: bool) -> Outline {
    Outline { winding, contours: tiles.into_iter().map(plate).collect(), ..Outline::empty() }
}

/// 角 `join` の、太さ `width` の線で引いた長方形 `rect` の縁の輪郭。
///
/// # 契約
/// - 後: 角を落とすか切るか丸めた外の縁と、線が入り切れば内の縁 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 4], Real, Join) -> Vec<Contour>)]
#[must_use]
pub fn banded(rect: Edges, width: Real, join: Join) -> Vec<Contour> {
    let ([left, top, right, bottom], width) = (ordered(rect), width.abs());
    let half = width * Real::HALF;
    let outer = [left - half, top - half, right + half, bottom + half];
    let cut = |cut: Real| {
        let [west, north, east, south] = outer;
        ribbon(
            [west, top - cut],
            &[[left - cut, north], [right + cut, north], [east, top - cut], [east, bottom + cut], [right + cut, south], [left - cut, south], [west, bottom + cut]],
        )
    };
    let edge = match join {
        Join::Round => rounded(outer, fitting(outer, [half, half])),
        Join::Miter(limit) if limit.below(DIAGONAL) => cut((limit.real() * DIAGONAL.real() - Real::ONE).larger(Real::ZERO) * half),
        Join::MiterOrBevel(limit) if !DIAGONAL.at_most(limit) => cut(Real::ZERO),
        Join::Bevel => cut(Real::ZERO),
        Join::Miter(_) | Join::MiterOrBevel(_) => plate(outer),
    };
    let inner = (width.below(right - left) && width.below(bottom - top)).then(|| plate([left + half, top + half, right - half, bottom - half]));
    core::iter::once(edge).chain(inner).collect()
}

/// 角の尖りが長方形の角を切らない長さか。
///
/// # 契約
/// - 後: 尖らせる角で、限りが 2 の平方根以上なら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub const fn squared(join: Join) -> bool {
    match join {
        Join::Miter(limit) | Join::MiterOrBevel(limit) => DIAGONAL.at_most(limit),
        Join::Bevel | Join::Round => false,
    }
}

/// 角の半径 `radius` の丸い長方形 `rect` の縁を、太さ `width` の線で引いた輪郭。
///
/// # 契約
/// - 前: `rect` の縁は小さい順で、`radius` は辺の半分まで @caller
/// - 後: 半径を太さの半分だけ増やした外の縁と、線が入り切れば、減らした内の縁 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 4], Real, Real) -> Vec<Contour>)]
#[must_use]
pub fn hoop([left, top, right, bottom]: Edges, radius: Real, width: Real) -> Vec<Contour> {
    let width = width.abs();
    let half = width * Real::HALF;
    let curled = |rect: Edges, radius: Real| rounded(rect, fitting(rect, [radius, radius]));
    let outer = curled([left - half, top - half, right + half, bottom + half], half + radius);
    let inner = (width.below(right - left) && width.below(bottom - top)).then(|| {
        let rect = [left + half, top + half, right - half, bottom - half];
        if half.below(radius) { curled(rect, radius - half) } else { plate(rect) }
    });
    core::iter::once(outer).chain(inner).collect()
}
