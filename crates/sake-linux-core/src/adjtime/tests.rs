use proptest::prelude::*;

use super::{adjustable, answer, asked, Asked, Layout, Now};
use crate::errno::Errno;
use crate::little::read;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_reading_needs_no_privilege(modes in prop_oneof![0_u32..0x10000, any::<u32>()], privileged in any::<bool>()) {
        let adjtime = modes / 0x8000 % 2 == 1;
        let wanted = if adjtime && modes % 2 == 0 {
            Err(Errno::Invalid)
        } else {
            let reads = if adjtime { modes / 0x2000 % 2 == 1 && modes / 0x100 % 2 == 0 } else { modes == 0 };
            if reads { Ok(Asked::Read) } else if privileged { Ok(Asked::Change) } else { Err(Errno::NotPermitted) }
        };
        prop_assert_eq!(asked(modes, privileged), wanted);
    }

    #[test]
    fn only_the_wall_clock_is_adjustable(clock in prop_oneof![0_u32..20, any::<u32>()]) {
        let wanted = match clock {
            0 => Ok(()),
            1..=9 | 11 => Err(Errno::NotSupported),
            10 | 12..=0x7FFF_FFFF => Err(Errno::Invalid),
            _ => if clock % 8 == 3 { Err(Errno::Invalid) } else { Err(Errno::NotSupported) },
        };
        prop_assert_eq!(adjustable(clock), wanted);
    }

    #[test]
    fn the_record_describes_an_unsynchronized_clock(wide in any::<bool>(), seconds in any::<u32>(), microseconds in 0_u64..1_000_000, filler in any::<u8>()) {
        let layout = if wide { Layout::Wide } else { Layout::Narrow };
        let mut record = vec![filler; layout.size()];
        answer(layout, &mut record, Now { seconds: seconds.into(), microseconds });
        let (width, status, time, tick, padding) = if wide { (8, 40, 72, 88, 44) } else { (4, 20, 36, 44, 84) };
        prop_assert_eq!(read(&record, 0, 4), read(&[filler; 4], 0, 4));
        prop_assert_eq!(read(&record, status, 4), 0x40);
        prop_assert_eq!(read(&record, time, width), u64::from(seconds));
        prop_assert_eq!(read(&record, time.saturating_add(width), width), microseconds);
        prop_assert_eq!(read(&record, tick, width), 10_000);
        prop_assert_eq!(read(&record, padding, 4), if wide { read(&[filler; 4], 0, 4) } else { 0 });
    }
}
