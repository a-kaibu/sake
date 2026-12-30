use proptest::prelude::*;

use super::{Cooperative, cooperative};

/// 旗の一つずつを見る数え方。
fn by_bits(flags: u32, windowless: bool) -> Cooperative {
    let bit = |number: u32| flags.checked_shr(number).is_some_and(|rest| rest.checked_rem(2) == Some(1));
    let (exclusive, nonexclusive, foreground, background, no_win_key) = (bit(0), bit(1), bit(2), bit(3), bit(4));
    if flags >= 0x20 || exclusive == nonexclusive || foreground == background {
        return Cooperative::Invalid;
    }
    if nonexclusive && background {
        return if no_win_key { Cooperative::Unsupported } else { Cooperative::Background };
    }
    match (windowless, exclusive, background) {
        (true, _, _) => Cooperative::Windowless,
        (false, false, _) => Cooperative::Foreground,
        (false, true, true) => Cooperative::Unsupported,
        (false, true, false) => Cooperative::Unmeasured,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_only_one_flag_of_each_pair_is_accepted(flags in prop_oneof![0..0x40_u32, any::<u32>()], windowless: bool) {
        prop_assert_eq!(cooperative(flags, windowless), by_bits(flags, windowless));
    }
}
