use proptest::prelude::*;

use super::{Allowance, PAGE, Pages, Populate, populate};
use crate::errno::Errno;
use crate::remap::Stretch;

proptest! {
    #[test]
    fn the_range_covers_every_touched_page(at in prop_oneof![0_u64..1 << 32, any::<u64>()], length in prop_oneof![0_u64..1 << 20, any::<u64>()], flags in 0_u32..4) {
        prop_assert_eq!(populate(flags), match flags { 0 => Ok(Populate::Now), 1 => Ok(Populate::OnFault), _ => Err(Errno::Invalid) });
        // (128 ビットで丸めた長さを、64 ビットに回り込ませたもの)
        let spanned = u128::from(length).wrapping_add(u128::from(at & (PAGE - 1))).next_multiple_of(u128::from(PAGE));
        let rounded = u64::try_from(spanned & u128::from(u64::MAX)).unwrap();
        let start = at & !(PAGE - 1);
        let end = u128::from(start).wrapping_add(u128::from(rounded));
        let wanted = u64::try_from(end).map(|end| start..end).map_err(|_| Errno::Invalid);
        let found = Pages::touching(Stretch { at, length });
        prop_assert_eq!(found.length(), rounded);
        prop_assert_eq!(found.range(), wanted);
    }

    #[test]
    fn the_allowance_counts_whole_pages(limit in prop_oneof![0_u64..1 << 16, any::<u64>()], total in prop_oneof![0_u64..1 << 16, any::<u64>()], privileged in any::<bool>()) {
        let allowance = Allowance { limit, privileged };
        prop_assert_eq!(allowance.may_lock(), if privileged || limit > 0 { Ok(()) } else { Err(Errno::NotPermitted) });
        prop_assert_eq!(allowance.holds(total), privileged || total / PAGE <= limit / PAGE);
    }
}
