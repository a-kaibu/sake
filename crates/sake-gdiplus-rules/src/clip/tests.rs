use super::{Area, Block, Combine};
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
