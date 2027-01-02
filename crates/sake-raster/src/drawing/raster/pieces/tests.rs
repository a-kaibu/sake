//! 切り分けた三角形の、元の三角形との関係を確かめる。

use std::num::NonZeroU16;

use proptest::prelude::*;

use super::super::{Blend, Canvas, Corner, GRID, Mesh, Shade};
use super::{Axis, Piece, Side, Spot, pieces};
use crate::geom::{Rect, edge};

/// 試す範囲の大きさ。
const SIZE: [u16; 2] = [16, 12];

/// 位置 `at` (1/256 画素) の頂点。座標の横は位置の横。
fn corner([x, y]: [i32; 2]) -> Corner {
    let place = [x, y].map(|at| f32::from(i16::try_from(at).unwrap()) / 256.0);
    Corner { x: i64::from(x), y: i64::from(y), place, color: [0; 4], glow: [0; 4], uv: place }
}

/// 位置 `places` の三角形を切り分けたもの。面積が無ければ空。
fn cut(places: [[i32; 2]; 3]) -> Vec<Piece> {
    let [right, bottom] = SIZE.map(u32::from);
    let mut mesh = Mesh::new(&places.map(corner), Rect { left: 0, top: 0, right, bottom }).unwrap();
    mesh.triangle([0, 1, 2], true).as_ref().map_or_else(Vec::new, |triangle| pieces(triangle).into_vec())
}

/// 位置 `at` の塗る三角形の頂点。
fn spot(at: [i32; 2]) -> Spot {
    let Corner { x, y, place, uv, .. } = corner(at);
    Spot { at: [x, y], place, color: [0.0; 4], uv }
}

/// 範囲の内と、その周りの位置。
fn place() -> impl Strategy<Value = [i32; 2]> {
    [-2_000i32..6_000, -2_000i32..5_000]
}

/// 三角形 `piece` が画素 (`x`, `y`) を覆うか。
fn covers(piece: &Piece, x: i64, y: i64) -> bool {
    let outline = piece.outline();
    outline.rows(12).contains(&y) && outline.span(y, 16).contains(&x)
}

proptest! {
    /// 数えた画素は、範囲の中だけを一つの色で塗って変わった画素と同じ数。
    #[test]
    fn counted_pixels_are_the_painted_ones(places in [place(), place(), place()], [left, right] in [0u32..=16, 0u32..=16], [top, bottom] in [0u32..=12, 0u32..=12]) {
        let [width, height] = SIZE;
        let mut mesh = Mesh::new(&places.map(corner), Rect { left: 0, top: 0, right: u32::from(width), bottom: u32::from(height) }).unwrap();
        if let Some(triangle) = mesh.triangle([0, 1, 2], true) {
            let clip = Rect { left, top, right, bottom };
            let mut pixels = vec![[0; 4]; 16 * 12];
            Canvas { width, height, alpha: false, pixels: &mut pixels }.paint(&triangle, &Shade::Flat([255; 4]), Blend::Replace, None, clip);
            let painted = pixels.iter().filter(|pixel| **pixel != [0; 4]).count();
            prop_assert_eq!(triangle.pixels(clip), u64::try_from(painted).unwrap());
        }
    }

    /// 塗る三角形は、元の頂点を初めとする時計回りの同じ三頂点で、面積の無いときだけ無い。
    #[test]
    fn pieces_go_clockwise_from_their_base(places in [place(), place(), place()]) {
        let [base, here, next] = places.map(spot);
        let turn = edge(base.at.into(), here.at.into(), next.at.into());
        let made = Piece::new(base, here, next).map(|piece| piece.spots.map(|spot| spot.at));
        prop_assert_eq!(made.is_none(), turn == 0);
        if let Some([first, second, third]) = made {
            prop_assert_eq!(first, base.at);
            prop_assert_eq!(edge(first.into(), second.into(), third.into()), turn.abs());
            prop_assert!([second, third] == [here.at, next.at] || [second, third] == [next.at, here.at]);
        }
    }

    /// 切り分けた三角形は範囲の中にあり、互いに重ならず、辺から離れた画素を元の三角形と同じだけ覆う。どれも同じ頂点から始まる。
    #[test]
    fn cut_pieces_stay_inside_and_cover_the_same_pixels(places in [place(), place(), place()]) {
        let made = cut(places);
        let [a, b, c] = places.map(spot);
        let whole = Piece::new(a, b, c);
        // 右と下の半画素の帯に頂点があれば、その端では切らず、別の端で切った点を帯の中へ収めるので、形が半画素まで変わる。
        let banded = places.iter().flat_map(|at| at.iter().zip([3_968..=4_096, 2_944..=3_072])).any(|(at, band)| band.contains(at));
        for piece in &made {
            prop_assert_eq!(piece.spots[0].at, made[0].spots[0].at);
            for Spot { at: [x, y], uv: [u, v], place: [left, top], .. } in piece.spots {
                prop_assert!((-128..=4_096).contains(&x) && (-128..=3_072).contains(&y), "({x}, {y})");
                // 座標は位置と同じ平面なので、切った点でも位置に付いてくる。
                prop_assert!(banded || (u + 0.5 - left).abs() < 0.01 && (v + 0.5 - top).abs() < 0.01, "({u}, {v}) ({left}, {top})");
            }
        }
        for (x, y) in (0..12).flat_map(|y| (0..16).map(move |x| (x, y))) {
            let count = made.iter().filter(|piece| covers(piece, x, y)).count();
            prop_assert!(count <= 1, "({x}, {y}) を {count} 度描く");
            // 切った点の丸めは辺を 1/256 画素より小さくずらす。
            let at = [x, y].map(|at| at.saturating_mul(GRID));
            let near = [(a, b), (b, c), (c, a)].into_iter().any(|(from, to)| edge(from.at.into(), to.at.into(), at.into()).abs() < 24_000);
            prop_assert!(near || banded || (count == 1) == whole.is_some_and(|piece| covers(&piece, x, y)), "({x}, {y})");
        }
    }
}

/// 0 から大きさまでの頂点では切らず、越えた端だけで切る。
#[test]
fn only_the_passed_sides_cut() {
    let axes = SIZE.map(|len| Axis::of(NonZeroU16::new(len).unwrap()));
    let passed = |place: [f32; 2]| Side::ALL.map(|side| side.passed(&Corner { place, ..corner([0, 0]) }, &axes));
    assert_eq!(passed([0.0, 0.0]), [false; 4]);
    assert_eq!(passed([16.0, 12.0]), [false; 4]);
    assert_eq!(passed([-0.001, 3.0]), [true, false, false, false]);
    assert_eq!(passed([16.001, 3.0]), [false, true, false, false]);
    assert_eq!(passed([3.0, -0.001]), [false, false, true, false]);
    assert_eq!(passed([3.0, 12.001]), [false, false, false, true]);
    // 切らない三角形の頂点はそのまま残る。
    let made = cut([[2_560, 2_560], [0, 256], [2_560, 256]]);
    assert_eq!(made.iter().map(|piece| piece.spots.map(|spot| spot.at)).collect::<Vec<_>>(), [[[0, 256], [2_560, 256], [2_560, 2_560]]]);
}
