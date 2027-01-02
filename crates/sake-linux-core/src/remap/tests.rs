use proptest::prelude::*;

use super::{Growth, protecting, advice, advised, remapped, synced, Advice, Asked, Bounds, Place, Stretch};
use crate::robust::Width;
use crate::errno::Errno;

const END: u64 = 0x1_0000;

fn places() -> impl Strategy<Value = u64> {
    prop_oneof![(0_u64..20).prop_map(|page| page.saturating_mul(4096)), 0_u64..9000, Just(u64::MAX - 4095), Just(u64::MAX)]
}

proptest! {
    #[test]
    fn advices_are_those_of_linux(number in 0_u32..130) {
        let known = [0, 1, 2, 3, 4, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 100, 101];
        prop_assert_eq!(advice(number).is_ok(), known.contains(&number));
        prop_assert_eq!(advice(number) == Ok(Advice::Discard), number == 4 || number == 24);
        prop_assert_eq!(advice(number) == Ok(Advice::Lazy), number == 8);
        prop_assert_eq!(advice(number) == Ok(Advice::Privileged), number == 100 || number == 101);
    }

    #[test]
    fn ranges_are_whole_pages(at in places(), length in places(), flags in 0_u32..10, narrow in any::<bool>()) {
        let (word, most) = if narrow { (Width::Narrow, u64::from(u32::MAX)) } else { (Width::Long, u64::MAX) };
        let stretch = Stretch { at: at & most, length: length & most };
        let Stretch { at, length } = stretch;
        let pages = length.checked_next_multiple_of(4096).filter(|pages| *pages <= most);
        let end = |pages: u64| at.checked_add(pages).filter(|end| *end <= most);
        let advised_as = pages.and_then(end).filter(|_| at.is_multiple_of(4096)).map(|end| at..end).ok_or(Errno::Invalid);
        prop_assert_eq!(advised(stretch, word), advised_as);
        let refused = flags > 7 || flags & 5 == 5 || !at.is_multiple_of(4096);
        let synced_end = end(pages.unwrap_or(0));
        let synced_as = if refused { Err(Errno::Invalid) } else { synced_end.map(|end| at..end).ok_or(Errno::NoMemory) };
        prop_assert_eq!(synced(stretch, flags, word), synced_as);
    }

    #[test]
    fn moves_are_checked_as_linux_does(at in places(), old in places(), length in places(), flags in 0_u64..9, to in places()) {
        let answer = remapped(Asked { old: Stretch { at, length: old }, length, flags, to }, Bounds { word: Width::Long, end: END });
        let (may_move, fixed, keep) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
        if flags > 7 || (fixed && !may_move) || (keep && (!may_move || old != length)) || !at.is_multiple_of(4096) || length == 0 {
            prop_assert_eq!(answer, Err(Errno::Invalid));
        } else if let Ok(done) = answer {
            prop_assert!(done.length >= length && done.length.is_multiple_of(4096));
            if let Place::At(target) = done.place {
                prop_assert_eq!(target, to);
                let apart = to.saturating_add(done.length) <= at || at.saturating_add(done.old.length) <= to;
                prop_assert!(apart && to.saturating_add(done.length) <= END);
            }
            prop_assert_eq!(done.place == Place::Here, !may_move);
        } else {
            let beyond = length.checked_next_multiple_of(4096).is_none_or(|pages| pages > END || to > END.saturating_sub(pages));
            let overlapping = fixed && to < at.saturating_add(old.wrapping_add(4095) & !4095) && at < to.saturating_add(length);
            let misplaced = (fixed || keep) && (!to.is_multiple_of(4096) || beyond || overlapping);
            prop_assert!(misplaced || length.checked_next_multiple_of(4096).is_none());
        }
    }
}

proptest! {
    #[test]
    fn protections_are_checked_in_order(at in places(), length in places(), rights in prop_oneof![0_u64..16, Just(0x0100_0001), Just(0x0300_0000), Just(16), Just(1 << 32)]) {
        let found = protecting(Stretch { at, length }, rights);
        // 別の数え方: 128 ビットで終わりを出す。
        let low = rights % (1 << 32);
        let end = u128::from(length).div_ceil(4096).saturating_mul(4096).saturating_add(u128::from(at));
        let both = low & 0x0300_0000 == 0x0300_0000;
        if both || at % 4096 != 0 {
            prop_assert_eq!(found, Err(Errno::Invalid));
        } else if length == 0 {
            prop_assert_eq!(found, Ok(None));
        } else if end > u128::from(u64::MAX) {
            prop_assert_eq!(found, Err(Errno::NoMemory));
        } else if rights >= 1 << 32 || (low & !0x0300_0000) >= 16 {
            prop_assert_eq!(found, Err(Errno::Invalid));
        } else {
            let found = found.map(|found| found.map(|found| (found.range, u64::from(found.rights), found.growth)));
            let growth = if low >= 0x0100_0000 { Growth::Grows } else { Growth::Stays };
            prop_assert_eq!(found, Ok(Some((at..u64::try_from(end).unwrap(), low % 16, growth))));
        }
    }
}
