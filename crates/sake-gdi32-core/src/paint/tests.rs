use proptest::prelude::*;
use sake_geom::{Point, Size};

use super::*;

/// [`runs`] の行の頭と列を合わせた、行ごとの画素の範囲。
fn painted(found: Option<(core::iter::StepBy<core::ops::Range<usize>>, core::ops::Range<usize>)>) -> Option<Vec<core::ops::Range<usize>>> {
    let (rows, columns) = found?;
    Some(rows.map(|row| row.saturating_add(columns.start)..row.saturating_add(columns.end)).collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 負の大きさの矩形は、点の手前側の同じ大きさの矩形。
    #[test]
    fn a_signed_area_has_the_size_of_its_magnitude(x in -1000i64..1000, y in -1000i64..1000, width in -100i32..100, height in -100i32..100) {
        let area = signed_area(Point { x, y }, Size { width, height });
        prop_assert_eq!(area.right.saturating_sub(area.left), i64::from(width.unsigned_abs()));
        prop_assert_eq!(area.bottom.saturating_sub(area.top), i64::from(height.unsigned_abs()));
        prop_assert!(area.left == x || area.right == x);
        prop_assert!(area.top == y || area.bottom == y);
    }

    /// 網の番号は 64 より小さく、8 画素ごとに繰り返す。
    #[test]
    fn the_dither_index_repeats_every_eight_pixels(x in 0u32..0x1000_0000, y in 0u32..0x1000_0000) {
        let at = dither_index(Point { x, y });
        prop_assert!(at < 64);
        prop_assert_eq!(at, dither_index(Point { x: x.saturating_add(8), y: y.saturating_add(8) }));
    }

    /// 網かけは原点を動かすと同じだけずれ、重ねた形は元の二つの形の和になる。
    #[test]
    fn hatches_move_with_the_origin(style in 0u32..4, x in 8u32..1000, y in 8u32..1000, dx in 0i32..8, dy in 0i32..8) {
        let zero = Point { x: 0, y: 0 };
        let moved = Point { x: x.saturating_add(dx.cast_unsigned()), y: y.saturating_add(dy.cast_unsigned()) };
        prop_assert_eq!(hatch_line(style, moved, Point { x: dx, y: dy }), hatch_line(style, Point { x, y }, zero));
        let at = Point { x, y };
        prop_assert_eq!(hatch_line(4, at, zero), hatch_line(0, at, zero) || hatch_line(1, at, zero));
        prop_assert_eq!(hatch_line(5, at, zero), hatch_line(2, at, zero) || hatch_line(3, at, zero));
    }

    /// 模様の行の始まりは模様の中にあり、高さごとに繰り返す。
    #[test]
    fn tile_rows_stay_inside_the_tile(y in 0u32..100_000, from in -100i32..100, width in 1u32..64, height in 1u32..64) {
        let tile = Size { width, height };
        let row = tile_row(y, from, tile);
        prop_assert!(row < host_len(width.saturating_mul(height)));
        prop_assert_eq!(row, tile_row(y.saturating_add(height), from, tile));
    }

    /// 左の端は lead の位置で、一画素ごとに step ずつ進む。
    #[test]
    fn a_position_advances_by_the_step(lead in 0u32..1000, left in 0u32..1000, step in 1u32..5, n in 0u32..1000) {
        let along = Along { lead, left, step };
        prop_assert_eq!(along.at(left), lead);
        prop_assert_eq!(along.at(left.saturating_add(n)), lead.saturating_add(n.saturating_mul(step)));
    }

    /// 帯の画素の範囲は、矩形の行ごとに矩形の幅の画素を持つ。
    #[test]
    fn runs_cover_the_area_once(width in 1usize..40, left in 0usize..20, columns in 1usize..20, rows in 2usize..10, first in 0usize..10) {
        let right = left.saturating_add(columns);
        prop_assume!(right <= width);
        let cells = first.saturating_mul(width)..first.saturating_add(rows).saturating_mul(width);
        let area = Area { left: i64::try_from(left).unwrap(), top: i64::try_from(first).unwrap(), right: i64::try_from(right).unwrap(), bottom: i64::try_from(first.saturating_add(rows)).unwrap() };
        let found = painted(runs(cells.clone(), width, area)).unwrap();
        prop_assert_eq!(found.len(), rows);
        for (row, run) in found.iter().enumerate() {
            prop_assert_eq!(run.len(), columns);
            prop_assert_eq!(run.start, cells.start.saturating_add(row.saturating_mul(width)).saturating_add(left));
        }
        let line = Area { bottom: area.top.saturating_add(1), ..area };
        let one = first..first.saturating_add(columns);
        prop_assert_eq!(painted(runs(one.clone(), width, line)), Some(vec![one]));
        prop_assert_eq!(words(cells.start.saturating_mul(4)..cells.end.saturating_mul(4)), cells);
    }

    /// 画素の番号と点の番地は、幅と 8 バイトで並ぶ。
    #[test]
    fn indexes_and_addresses_step_evenly(x in 0i64..1000, y in 0i64..1000, width in 1000u32..2000, points in 0u32..0x7000_0000, index in 0u32..1000) {
        let here = pixel_index(Point { x, y }, width).unwrap();
        prop_assert_eq!(pixel_index(Point { x, y: y.saturating_add(1) }, width), here.checked_add(host_len(width)));
        let next = Points(points).at(index.saturating_add(1));
        prop_assert_eq!(next, Points(points).at(index).and_then(|at| at.checked_add(8)));
        prop_assert_eq!(Points(points).at(u32::MAX), None);
    }

    /// 上から下への大きさは高さの符号を逆にし、形式の一画素はバイト数 (8 ビット以下は 1)。
    #[test]
    fn top_down_sizes_and_cell_steps(width in 0u32..4096, height in 0u32..4096) {
        let size = top_down(Size { width, height }).unwrap();
        prop_assert_eq!(size.height, height.cast_signed().saturating_neg());
        prop_assert_eq!(size.width, width.cast_signed());
        for (depth, bytes) in [(Depth::Indexed1, 1), (Depth::Indexed8, 1), (Depth::Rgb24, 3), (Depth::Rgb32, 4)] {
            prop_assert_eq!(cell_step(depth), bytes);
        }
    }
}
