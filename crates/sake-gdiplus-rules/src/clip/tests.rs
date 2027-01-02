use sake_geom::FillRule;
use super::{Area, Block, Combine, covering, path, surface};
use crate::Point;
use proptest::prelude::*;
use sake_vector::real::Real;

const MODES: [Combine; 6] = [Combine::Replace, Combine::Intersect, Combine::Union, Combine::Xor, Combine::Exclude, Combine::Complement];

fn block() -> impl Strategy<Value = Block> {
    (0_i32..8, 0_i32..8, 0_i32..8, 0_i32..8).prop_map(|(left, top, right, bottom)| Block { left, top, right, bottom })
}

fn area() -> impl Strategy<Value = Area> {
    prop::collection::vec((block(), 0_u32..6), 0..5).prop_map(|steps| {
        steps.into_iter().fold(Area::of(Block { left: 0, top: 0, right: 0, bottom: 0 }), |held, (block, mode)| {
            held.combined(&Area::of(block), Combine::of(mode).unwrap_or(Combine::Union))
        })
    })
}

fn has(area: &Area, x: i32, y: i32) -> usize {
    area.blocks().iter().filter(|block| block.left <= x && x < block.right && block.top <= y && y < block.bottom).count()
}

proptest! {
    #[test]
    fn a_rectangle_path_clips_its_pixels(left in 0i32..40, top in 0i32..40, width in 1i32..30, height in 1i32..30) {
        let at = |x: i32, y: i32| Point { x: Real::from_int(x), y: Real::from_int(y) };
        let (right, bottom) = (left.saturating_add(width), top.saturating_add(height));
        let nodes = [(at(left, top), 0), (at(right, top), 1), (at(right, bottom), 1), (at(left, bottom), 0x81)];
        let found = path::covered(&nodes, FillRule::Alternate);
        prop_assert_eq!(found.and_then(|area| area.bounds()), Some(Block { left, top, right, bottom }));
    }

    #[test]
    fn every_combine_matches_its_truth_table(old in area(), new in area()) {
        for how in MODES {
            let made = old.combined(&new, how);
            for y in -1_i32..9 {
                for x in -1_i32..9 {
                    let (a, b) = (has(&old, x, y) > 0, has(&new, x, y) > 0);
                    let wanted = match how {
                        Combine::Replace => b,
                        Combine::Intersect => a && b,
                        Combine::Union => a || b,
                        Combine::Xor => a != b,
                        Combine::Exclude => a && !b,
                        Combine::Complement => b && !a,
                    };
                    prop_assert_eq!(has(&made, x, y), usize::from(wanted), "{:?} at {} {}", how, x, y);
                }
            }
        }
    }

    #[test]
    fn a_move_keeps_the_count(held in area(), across in -5_i32..5, down in -5_i32..5) {
        let moved = held.moved(Real::from_int(across), Real::from_int(down));
        for y in -8_i32..16 {
            for x in -8_i32..16 {
                prop_assert_eq!(has(&moved, x, y), has(&held, x.saturating_sub(across), y.saturating_sub(down)));
            }
        }
    }

    #[test]
    fn a_block_is_whole_or_missed_only_when_uncut(held in area(), probe in block()) {
        let inside = |x: i32, y: i32| probe.left <= x && x < probe.right && probe.top <= y && y < probe.bottom;
        if held.leaves_whole(probe) {
            let pixels: Vec<bool> = (0_i32..8).flat_map(|y| (0_i32..8).map(move |x| (x, y))).filter(|&(x, y)| inside(x, y)).map(|(x, y)| has(&held, x, y) > 0).collect();
            prop_assert!(pixels.iter().all(|&kept| kept) || pixels.iter().all(|&kept| !kept));
        }
    }
}

proptest! {
    #[test]
    fn a_surface_holds_the_pixels_inside_it(
        width in 0u32..12, height in 0u32..12,
        rects in proptest::collection::vec([-4i64..16, -4i64..16, -4i64..16, -4i64..16], 0..3),
        x in -2i32..14, y in -2i32..14,
    ) {
        let holds = |area: &Area| area.blocks().iter().any(|block| block.left <= x && x < block.right && block.top <= y && y < block.bottom);
        let inside = 0 <= x && i64::from(x) < i64::from(width) && 0 <= y && i64::from(y) < i64::from(height);
        prop_assert_eq!(holds(&surface(sake_geom::Size { width, height })), inside);
        let (at, line) = (i64::from(x), i64::from(y));
        let drawn = rects.iter().any(|&[left, top, right, bottom]| left <= at && at < right && top <= line && line < bottom);
        prop_assert_eq!(holds(&covering(&rects)), drawn);
    }
}

proptest! {
    #[test]
    fn meeting_and_cutting_split_the_pixels(one in area(), other in area(), x in -1_i32..9, y in -1_i32..9) {
        prop_assert_eq!(has(&one.met(&other), x, y) > 0, has(&one, x, y) > 0 && has(&other, x, y) > 0);
        prop_assert_eq!(has(&one.without(&other), x, y) > 0, has(&one, x, y) > 0 && has(&other, x, y) == 0);
    }

    #[test]
    fn the_bounds_are_the_least_block_around_every_pixel(held in area(), x in -1_i32..9, y in -1_i32..9) {
        let Some(bounds) = held.bounds() else {
            prop_assert!(held.is_empty());
            return Ok(());
        };
        if has(&held, x, y) > 0 {
            prop_assert!(bounds.left <= x && x < bounds.right && bounds.top <= y && y < bounds.bottom);
        }
        for (reached, side) in [
            (held.blocks().iter().map(|block| block.left).min(), bounds.left),
            (held.blocks().iter().map(|block| block.top).min(), bounds.top),
            (held.blocks().iter().map(|block| block.right).max(), bounds.right),
            (held.blocks().iter().map(|block| block.bottom).max(), bounds.bottom),
        ] {
            prop_assert_eq!(reached, Some(side));
        }
    }

    #[test]
    fn only_the_whole_plane_is_everything(held in area()) {
        prop_assert!(!held.is_everything());
        let everything = Area::of(Block::EVERYTHING);
        prop_assert!(everything.is_everything());
        prop_assert_eq!(everything.met(&held).bounds(), held.bounds());
    }
}

proptest! {
    #[test]
    fn an_area_is_reached_at_its_pixels(x in -20_i32..20, y in -20_i32..20, quarter in 0_u32..4) {
        let area = Area::of(Block { left: 0, top: 0, right: 10, bottom: 10 });
        let offset = Real::from_int(quarter.cast_signed()) / Real::from_int(4);
        let at = Point { x: Real::from_int(x) + offset, y: Real::from_int(y) };
        let column = if quarter < 2 { x } else { x.saturating_add(1) };
        prop_assert_eq!(area.reaches(Block::under(at)), (0..10).contains(&column) && (0..10).contains(&y));
    }
}
