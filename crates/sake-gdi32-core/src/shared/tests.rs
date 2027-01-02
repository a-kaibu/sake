//! 子の写しと親の面の、行の対応。

use super::{Nested, PIXEL, Shared, run};
use proptest::prelude::*;
use sake_raster::geom::{Rect, Size};

/// 点ごとの定義で作った親の面と子の写しが、行の切れでまとめて写したものと、はみ出しと負の位置も含めて一致する。
#[test]
fn a_child_row_maps_pixel_by_pixel() {
    for root_size in [(1i64, 1i64), (4, 3), (6, 5)] {
        for size in [(1i64, 1i64), (3, 2), (7, 6)] {
            for across in -8..8i64 {
                for down in -7..7i64 {
                    let narrow = |(width, height): (i64, i64)| Size { width: u32::try_from(width).unwrap(), height: u32::try_from(height).unwrap() };
                    let shared = Shared { offset: (across, down), size: narrow(size), root_size: narrow(root_size) };
                    let pixel = |value: i64| u32::try_from(value).unwrap().to_le_bytes();
                    let inside = |x: i64, y: i64, (width, height): (i64, i64)| x >= 0 && y >= 0 && x < width && y < height;
                    let mut surface: Vec<u8> = (0..root_size.0 * root_size.1).flat_map(|at| pixel(at + 1)).collect();
                    let lifted: Vec<u8> = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))).flat_map(|(x, y)| {
                        let (rx, ry) = (across + x, down + y);
                        pixel(if inside(rx, ry, root_size) { ry * root_size.0 + rx + 1 } else { 0 })
                    }).collect();
                    assert_eq!(shared.lift(&surface, 0..lifted.len()), lifted);
                    // 行の途中から行の途中までの範囲も、全体の写しのその範囲。
                    for range in [0..4, 4..lifted.len(), lifted.len() / 3..lifted.len() * 2 / 3, lifted.len()..lifted.len()] {
                        assert_eq!(shared.lift(&surface, range.clone()), lifted.get(range).unwrap_or_default());
                    }
                    let drawn: Vec<u8> = (0..size.0 * size.1).flat_map(|at| pixel(at + 1000)).collect();
                    let expected: Vec<u8> = (0..root_size.1).flat_map(|y| (0..root_size.0).map(move |x| (x, y))).flat_map(|(x, y)| {
                        let (cx, cy) = (x - across, y - down);
                        pixel(if inside(cx, cy, size) { cy * size.0 + cx + 1000 } else { y * root_size.0 + x + 1 })
                    }).collect();
                    let mut covered = surface.clone();
                    shared.lower(&mut surface, &drawn);
                    assert_eq!(surface, expected);
                    let mut last = None;
                    shared.rows(&mut covered, |y, left, to| {
                        assert!(last < Some(y), "行は上から順に一度ずつ");
                        last = Some(y);
                        let from = (y * usize::try_from(size.0).unwrap() + left) * 4;
                        to.copy_from_slice(&drawn[from..from + to.len()]);
                    });
                    assert_eq!(covered, expected);
                }
            }
        }
    }
}

/// 子か親の外の行と、横に重ならない子は一切れも無い。
#[test]
fn rows_outside_either_surface_are_refused() {
    assert_eq!(run((4, 4), (0, 0), (4, 4), 4), None);
    assert_eq!(run((4, 4), (0, 0), (4, 4), -1), None);
    assert_eq!(run((4, 4), (0, -2), (4, 4), 1), None);
    assert_eq!(run((4, 4), (4, 0), (4, 4), 0), None);
    assert_eq!(run((4, 4), (-4, 0), (4, 4), 0), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 画面の長方形から作った場所でも、子の画素は親の面の同じ画面の点に当たる。写して戻すと親の面は変わらない。
    #[test]
    fn nested_windows_share_the_pixels_at_the_same_screen_point(parent in (-20i32..20, -20i32..20, 1i32..8, 1i32..8), child in (-25i32..25, -25i32..25, 1i32..8, 1i32..8)) {
        let rect = |(left, top, width, height): (i32, i32, i32, i32)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let (outer, inner) = (rect(parent), rect(child));
        let shared = Shared::within(Nested { parent: outer, child: inner });
        let Size { width, height } = outer.size();
        let bytes = Shared::len(Size { width, height });
        let mut surface: Vec<u8> = (0..bytes).map(|at| u8::try_from(at.rem_euclid(251)).unwrap()).collect();
        let lifted = shared.lift(&surface, 0..Shared::len(shared.size()));
        let screen = (inner.left..inner.right).map(|x| (x, inner.top));
        for (column, (x, y)) in screen.enumerate() {
            let inside = x >= outer.left && x < outer.right && y >= outer.top && y < outer.bottom;
            let expected = inside.then(|| {
                let at = usize::try_from(y.saturating_sub(outer.top)).unwrap().saturating_mul(usize::try_from(outer.size().width).unwrap()).saturating_add(usize::try_from(x.saturating_sub(outer.left)).unwrap());
                surface[at.saturating_mul(PIXEL)]
            });
            prop_assert_eq!(lifted[column.saturating_mul(PIXEL)], expected.unwrap_or(0));
        }
        let before = surface.clone();
        shared.lower(&mut surface, &lifted);
        prop_assert_eq!(&surface, &before);
        let mut drawn = 0usize;
        shared.rows(&mut surface, |_, _, row| drawn = drawn.saturating_add(row.len()));
        let overlap = |a: i32, b: i32, c: i32, d: i32| usize::try_from(b.min(d).saturating_sub(a.max(c)).max(0)).unwrap();
        prop_assert_eq!(drawn, overlap(outer.left, outer.right, inner.left, inner.right).saturating_mul(overlap(outer.top, outer.bottom, inner.top, inner.bottom)).saturating_mul(PIXEL));
    }
}
