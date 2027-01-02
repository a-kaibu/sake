use proptest::prelude::*;

use super::*;

#[test]
fn only_the_privileged_hold_anything() {
    for (capable, user, named, held) in [(true, 5, true, Holding::Every), (false, 0, false, Holding::Every), (false, 0, true, Holding::Nothing), (false, 5, false, Holding::Nothing)] {
        assert_eq!(holding(Bearer { capable, user, named }), held);
    }
    assert_eq!(Holding::Every.sets().effective.count_ones(), 41);
}

#[test]
fn nothing_can_only_be_kept() {
    assert_eq!(change(Holding::Nothing, Holding::Nothing.sets()), Change::Same);
    assert_eq!(change(Holding::Every, Holding::Every.sets()), Change::Same);
    assert_eq!(change(Holding::Every, Holding::Nothing.sets()), Change::Partial);
    assert_eq!(change(Holding::Nothing, Holding::Every.sets()), Change::Forbidden);
    assert_eq!(change(Holding::Every, Sets { effective: 1, permitted: 0, inheritable: 0 }), Change::Forbidden);
}

proptest! {
    #[test]
    fn the_written_sets_read_back(effective in any::<u64>(), permitted in any::<u64>(), inheritable in any::<u64>()) {
        let sets = Sets { effective: effective & EVERY, permitted: permitted & EVERY, inheritable: inheritable & EVERY };
        prop_assert_eq!(requested(&reported(sets, Version::Two)), sets);
        let low = |set: u64| set & 0xFFFF_FFFF;
        let first = Sets { effective: low(sets.effective), permitted: low(sets.permitted), inheritable: low(sets.inheritable) };
        prop_assert_eq!(requested(&reported(sets, Version::One)), first);
        for version in [Version::One, Version::Two] {
            prop_assert_eq!(reported(sets, version).len(), version.length());
            prop_assert_eq!(Some(version.length()), version.structures().checked_mul(12));
        }
    }

    #[test]
    fn a_capability_comes_from_the_namespace_or_from_being_root(capable in any::<bool>(), user in 0u32..3, named in any::<bool>()) {
        let expected = if capable || (user == 0 && !named) { Holding::Every } else { Holding::Nothing };
        prop_assert_eq!(holding(Bearer { capable, user, named }), expected);
    }

    #[test]
    fn a_thread_without_capabilities_can_only_ask_for_none(effective in any::<u32>(), permitted in any::<u32>(), inheritable in any::<u32>()) {
        let wanted = Sets { effective: u64::from(effective), permitted: u64::from(permitted), inheritable: u64::from(inheritable) };
        let expected = if wanted == Sets::default() { Change::Same } else { Change::Forbidden };
        prop_assert_eq!(change(Holding::Nothing, wanted), expected);
    }
}
