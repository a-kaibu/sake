//! 図形の関数の判断の性質。

use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_raster::geom::Point as At;

use super::*;

fn area(left: i64, top: i64, right: i64, bottom: i64) -> Area {
    Area { left, top, right, bottom }
}

fn rectangle() -> impl Strategy<Value = Area> {
    (-5i64..5, -5i64..5, 2i64..8, 2i64..8).prop_map(|(left, top, width, height)| area(left, top, left.saturating_add(width), top.saturating_add(height)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn the_strips_and_the_interior_split_the_rectangle(rect in rectangle(), x in -8i64..16, y in -8i64..16) {
        let strips = frame_strips(rect).expect("小さい矩形");
        let at = At { x, y };
        let framed = strips.iter().filter(|strip| strip.contains(at)).count();
        let edge = rect.contains(at) && (x == rect.left || y == rect.top || x == rect.right.saturating_sub(1) || y == rect.bottom.saturating_sub(1));
        prop_assert_eq!(framed, usize::from(edge));
        let filled = box_interior(rect, true).contains(at);
        prop_assert_eq!(filled, rect.contains(at) && !edge);
        let past = box_interior(rect, false).contains(At { x: rect.right.saturating_sub(1), y });
        prop_assert!(!past);
    }

    /// 幅か高さが 2 に満たない矩形の枠は、実機の画素 (guest/gmadv.golden の frame.thin) を灯す。
    #[test]
    fn thin_frames_light_the_measured_pixels(x in -8i64..16, y in -8i64..16) {
        // (矩形, 灯る画素の箱)
        let measured = [
            (area(4, 4, 4, 4), area(3, 3, 5, 5)),
            (area(4, 4, 4, 8), area(3, 5, 5, 7)),
            (area(4, 4, 8, 4), area(4, 3, 8, 5)),
            (area(4, 4, 5, 5), area(4, 4, 5, 5)),
            (area(4, 4, 5, 8), area(4, 4, 5, 8)),
            (area(4, 4, 6, 6), area(4, 4, 6, 6)),
        ];
        let at = At { x, y };
        for (rect, lit) in measured {
            let strips = frame_strips(rect).expect("小さい矩形");
            prop_assert_eq!(strips.iter().any(|strip| strip.contains(at)), lit.contains(at), "{:?}", rect);
        }
    }

    #[test]
    fn a_clip_box_is_the_bounds_from_the_origin(rect in rectangle(), x in -4i64..4, y in -4i64..4) {
        let bytes = clip_box_bytes(Some(rect), Point { x, y });
        let words: Vec<i32> = bytes.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word)).collect();
        let wanted = [rect.left.saturating_sub(x), rect.top.saturating_sub(y), rect.right.saturating_sub(x), rect.bottom.saturating_sub(y)];
        prop_assert_eq!(words.into_iter().map(i64::from).collect::<Vec<_>>(), wanted.to_vec());
        prop_assert_eq!(clip_box_bytes(None, Point { x, y }), [0; 16]);
    }

    #[test]
    fn bezier_counts_are_whole_curves(count in 0u32..40) {
        prop_assert_eq!(bezier_count_fits(count), (1..14u32).any(|curves| count == curves.saturating_mul(3).saturating_add(1)));
        prop_assert_eq!(bezier_to_count_fits(count), (1..14u32).any(|curves| count == curves.saturating_mul(3)));
        prop_assert_eq!(last_used_point(count), (0..count).rev().find(|at| at.saturating_add(1) % 3 == 0));
    }

    #[test]
    fn the_counts_are_words_and_their_loops_split_the_points(counts in proptest::collection::vec(2u32..5, 0..5), base in any::<u32>(), lines in any::<u32>()) {
        prop_assert_eq!(count_bytes(lines).map(|bytes| bytes / 4), count_bytes(lines).map(|_| sake_num::host_len(lines)));
        prop_assert_eq!(count_address(Va::new(base), 2).map(Va::get), base.checked_add(8));
        let total = counts.iter().try_fold(Vertices::default(), |total, &count| total.with_polygon(count)).expect("小さい数").0;
        let points: Vec<u32> = (0..total).collect();
        let loops = split_loops(&points, &counts);
        prop_assert_eq!(loops.iter().map(Vec::len).collect::<Vec<_>>(), counts.iter().map(|&count| usize::clamped(count)).collect::<Vec<_>>());
        prop_assert_eq!(loops.concat(), points);
        prop_assert_eq!(Vertices(total).with_polygon(1), Err(Gdi32Case::PolygonUnderTwoVertices));
        prop_assert_eq!(Vertices(u32::MAX).with_polygon(2), Err(Gdi32Case::TooManyVertices));
    }

    #[test]
    fn the_frame_is_the_points_near_the_outside(first in rectangle(), second in rectangle(), w in -1i64..3, h in -1i64..3) {
        let region = combine_scanline(&[first, second], &[], Mode::Or);
        let frame = frame_of(&region, Size { width: w, height: h });
        for y in -6i64..14 {
            for x in -6i64..14 {
                let edge = (h.saturating_neg()..=h).any(|dy| (w.saturating_neg()..=w).any(|dx| !region.contains(At { x: x.saturating_add(dx), y: y.saturating_add(dy) })));
                let (found, inside) = (frame.contains(At { x, y }), region.contains(At { x, y }));
                prop_assert_eq!(found, inside && edge);
            }
        }
        prop_assert_eq!(frame_of(&Region::default(), Size { width: 1, height: 1 }), Region::default());
    }

    #[test]
    fn offsets_move_a_rectangle_back(to in rectangle(), from in rectangle()) {
        let (dx, dy) = Pair { to, from }.offset();
        let moved = moved_back(from, Point { x: dx, y: dy });
        prop_assert_eq!((moved.left, moved.top), (to.left, to.top));
        prop_assert_eq!(moved.right.saturating_sub(moved.left), from.right.saturating_sub(from.left));
    }

    #[test]
    fn memory_rows_mirror_a_bottom_up_surface(start in 0u32..8, end in 0u32..8, height in 0u32..8, row in 0u32..8) {
        let (up, flipped) = Rowed { height, top_down: false }.memory_rows(start..end);
        let (down, kept) = Rowed { height, top_down: true }.memory_rows(start..end);
        prop_assert!(flipped && !kept);
        let inside = row < height && down.contains(&row);
        prop_assert_eq!(inside, row >= start && row < end && row < height);
        if row < height {
            prop_assert_eq!(up.contains(&height.saturating_sub(row).saturating_sub(1)), inside);
        }
    }

    #[test]
    fn a_landed_point_comes_back_by_whole_pixels(x in any::<i32>(), y in any::<i32>(), by_x in -100i32..100, by_y in -100i32..100, radius in 0i64..100) {
        let back = device_position((i64::from(x), i64::from(y)), Point { x: by_x, y: by_y });
        prop_assert_eq!(back, (i64::from(x).saturating_sub(i64::from(by_x).saturating_mul(16)), i64::from(y).saturating_sub(i64::from(by_y).saturating_mul(16))));
        let center = Point { x: i64::from(x), y: i64::from(y) };
        let edge = |at: i64| i32::try_from(at.saturating_add(radius).saturating_mul(16)).is_ok() && i32::try_from(at.saturating_sub(radius).saturating_mul(16)).is_ok();
        prop_assert_eq!(arc_fits(center, radius), edge(center.x) && edge(center.y));
    }
}
