use proptest::prelude::*;

use super::{Interest, Interests, Key, Side, Source};

/// 読む側を見張る `count` 個を、`flags` の旗で登録する。
fn watching(count: u32, flags: u32, now: u32) -> Interests {
    let mut interests = Interests::default();
    for number in 0..count {
        let key = Key { description: u64::from(number), fd: number.cast_signed() };
        interests.set(key, Source { object: u64::from(number), side: Side::Read }, Interest { events: 1 | flags, data: u64::from(number) }, now);
    }
    interests
}

fn data(told: &[Interest]) -> Vec<u64> {
    told.iter().map(|interest| interest.data).collect()
}

proptest! {
    #[test]
    fn level_items_take_turns(count in 1_u32..6, most in 1_usize..6) {
        let mut interests = watching(count, 0, 1);
        let mut seen = Vec::new();
        for _ in 0..count {
            seen.extend(data(&interests.harvest(most, |_| 1)));
        }
        let all: Vec<u64> = (0..u64::from(count)).collect();
        let rounds: Vec<u64> = all.iter().copied().cycle().take(seen.len()).collect();
        prop_assert_eq!(seen, rounds);
    }

    #[test]
    fn edge_and_one_shot_items_are_told_once(count in 1_u32..6, one_shot in any::<bool>()) {
        let flags = if one_shot { 1 << 30 } else { 1 << 31 };
        let mut interests = watching(count, flags, 1);
        let all: Vec<u64> = (0..u64::from(count)).collect();
        prop_assert_eq!(data(&interests.harvest(8, |_| 1)), all.clone());
        prop_assert!(interests.harvest(8, |_| 1).is_empty());
        for number in 0..count {
            interests.wake(Source { object: u64::from(number), side: Side::Read }, 1);
        }
        let again = if one_shot { Vec::new() } else { all };
        prop_assert_eq!(data(&interests.harvest(8, |_| 1)), again);
    }

    #[test]
    fn only_wakes_for_what_is_watched_queue(bits in 0_u32..32, write_side in any::<bool>()) {
        let mut interests = watching(1, 0, 0);
        let side = if write_side { Side::Write } else { Side::Read };
        interests.wake(Source { object: 0, side }, bits);
        let woken = !write_side && bits & (1 | 8 | 16) != 0;
        prop_assert_eq!(interests.pending(|_| 1), woken);
    }

    #[test]
    fn closed_descriptions_are_forgotten(count in 1_u32..6, gone in 0_u64..6) {
        let mut interests = watching(count, 0, 1);
        interests.forget(gone);
        let left: Vec<u64> = (0..u64::from(count)).filter(|number| *number != gone).collect();
        prop_assert_eq!(data(&interests.harvest(8, |_| 1)), left);
        for number in 0..count {
            let key = Key { description: u64::from(number), fd: number.cast_signed() };
            prop_assert_eq!(interests.holds(key), u64::from(number) != gone);
            interests.remove(key);
        }
        prop_assert!(interests.harvest(8, |_| 1).is_empty());
    }
}
