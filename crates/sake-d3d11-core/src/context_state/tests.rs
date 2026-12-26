//! 状態を作る引数の性質。

use proptest::collection::vec;
use proptest::prelude::{Just, Strategy, any, prop_assert_eq, prop_oneof, proptest};

use super::{Asked, Emulated, KNOWN, listed_bytes};

fn level() -> impl Strategy<Value = u32> {
    prop_oneof![(0usize..KNOWN.len()).prop_map(|at| KNOWN.get(at).copied().unwrap_or_default()), Just(0xC200), any::<u32>()]
}

fn emulated() -> impl Strategy<Value = Emulated> {
    prop_oneof![Just(Emulated::Eleven), Just(Emulated::Ten)]
}

proptest! {
    #[test]
    fn the_first_level_the_interface_holds_is_chosen(levels in vec(level(), 0..6), single in any::<bool>(), emulated in emulated(), flags in prop_oneof![0u32..3, any::<u32>()], sdk in prop_oneof![Just(7u32), any::<u32>()]) {
        let highest = if emulated == Emulated::Ten { 0xA100 } else { u32::MAX };
        let allowed = sdk == 7 && flags == u32::from(single);
        let first = levels.iter().position(|level| !KNOWN.contains(level) || *level <= highest);
        let expected = first.and_then(|at| levels.get(at).copied()).filter(|level| allowed && KNOWN.contains(level));
        prop_assert_eq!(Asked { flags, sdk, levels: &levels, emulated }.chosen(single), expected);
    }
}

proptest! {
    #[test]
    fn the_listed_levels_are_read_four_bytes_each(many in prop_oneof![0u32..8192, any::<u32>()]) {
        prop_assert_eq!(u64::from(listed_bytes(many)), u64::from(many.min(4096)).saturating_mul(4));
    }
}
