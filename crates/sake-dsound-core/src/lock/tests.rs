//! 錠の範囲の性質。バッファの番地を 1 バイトずつ数えたものと比べる。

use proptest::prelude::*;

use super::{Held, Release, hold, release, split};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 二つの部分を並べると、`offset` から折り返して `bytes` 個の番地になる。
    #[test]
    fn parts_cover_the_range_around_the_end(size in 0..200u32, offset in 0..250u32, bytes in 0..250u32) {
        let found = split(size, Held { at: offset, len: bytes });
        if size == 0 || offset >= size || bytes == 0 || bytes > size {
            prop_assert_eq!(found, None);
            return Ok(());
        }
        let (first, second) = found.ok_or_else(|| TestCaseError::fail("範囲を拒んだ"))?;
        let asked: Vec<u32> = (offset..offset.saturating_add(bytes)).map(|at| at.checked_rem(size).unwrap_or(0)).collect();
        let given: Vec<u32> = (offset..offset.saturating_add(first)).chain(0..second).collect();
        prop_assert_eq!(given, asked);
    }

    /// どんな順に錠して外しても、残る錠はどれも重ならず、足せるのは今の錠に重ならない範囲だけ。
    #[test]
    fn held_ranges_never_overlap(ranges in prop::collection::vec((0..64u32, 1..16u32), 0..20)) {
        let mut own = Vec::new();
        for (at, len) in ranges {
            let range = Held { at, len };
            let free = own.iter().all(|held: &Held| (held.at..held.at.saturating_add(held.len)).all(|byte| !(at..at.saturating_add(len)).contains(&byte)));
            prop_assert!(own.iter().all(|held| held.overlaps(range) == range.overlaps(*held)) && own.iter().any(|held| held.overlaps(range)) != free);
            prop_assert_eq!(hold(&mut own, &[], range), free);
            let mut others = Vec::new();
            prop_assert!(!hold(&mut others, &own, range) || !free);
        }
    }

    /// 外すのは先頭を指した錠だけで、一つめが錠の先頭でなければ何も変わらない。
    #[test]
    fn releasing_frees_only_the_named_ranges(starts in prop::collection::btree_set(0..16u32, 0..6), first in prop::option::of(0..16u32), second in prop::option::of(0..16u32)) {
        let mut own: Vec<Held> = starts.iter().map(|at| Held { at: *at, len: 1 }).collect();
        let answer = release(&mut own, first, second);
        let left: Vec<u32> = own.iter().map(|held| held.at).collect();
        let found = first.is_some_and(|at| starts.contains(&at));
        let named = |at: u32| found && (Some(at) == first || Some(at) == second);
        prop_assert_eq!(left, starts.iter().copied().filter(|at| !named(*at)).collect::<Vec<_>>());
        let both = second.is_none_or(|at| starts.contains(&at) && Some(at) != first);
        match answer {
            Release::Done => prop_assert!(first.is_none() && second.is_none() || found && both),
            Release::Refused => prop_assert!(first.is_some() && (!found || !both)),
            Release::Unmeasured => prop_assert!(!found && second.is_some()),
        }
    }
}
