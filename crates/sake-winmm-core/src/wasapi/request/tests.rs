//! 旗と周期と長さの受け方の試験。

use crate::wasapi::convert::Quality;
use super::{Flagged, flags, negative};

#[test]
fn flags_follow_the_measured_table() {
    let plain = Flagged::Accepted { evented: false, converting: None };
    assert_eq!(flags(0), plain);
    assert_eq!(flags(0x7000_0000), plain);
    assert_eq!(flags(0x000C_0000), Flagged::Accepted { evented: true, converting: None });
    assert_eq!(flags(0x880C_0000), Flagged::Accepted { evented: true, converting: Some(Quality::Default) });
    assert_eq!(flags(0x0800_0000), Flagged::Refused(0x8007_0057));
    assert_eq!(flags(0x0001_0000), Flagged::Refused(0x8007_0057));
    assert_eq!(flags(2), Flagged::Refused(0x8889_0021));
    assert_eq!(flags(0x0002_0000), Flagged::Unmeasured);
    assert_eq!(flags(0x0010_0000), Flagged::Unmeasured);
    let order = [
        (0x0001_0001, 0x8007_0057),
        (0x0040_0008, 0x8889_0021),
        (0x0102_0000, 0x8007_0057),
        (0x0102_0001, 0x8889_0021),
        (0x8800_0001, 0x8889_0021),
    ];
    for (given, code) in order {
        assert_eq!(flags(given), Flagged::Refused(code));
    }
}

proptest::proptest! {
    #[test]
    fn properties_follow_the_measured_table(
        size in proptest::sample::select(vec![0_u32, 8, 11, 12, 13, 15, 16, 17, 20]),
        offload in 0_u32..3,
        category in 0_u32..20,
        options in 0_u32..0x40,
        flags in proptest::prelude::any::<u32>(),
    ) {
        let answer = super::properties(super::Properties { size, offload, category, options });
        let wrong = !super::PROPERTY_SIZES.contains(&size) || category > 14 || options > 0xF;
        let expected = match (wrong, options % 2, offload) {
            (true, _, _) => 0x8007_0057,
            (false, 1, _) => 0x8889_0027,
            (false, _, 0) => 0,
            (false, _, _) => 0x8889_0022,
        };
        proptest::prop_assert_eq!(answer, expected);
        let refused = super::unplayable(crate::wasapi::audio::Chosen { category, options });
        let expected = if options & 8 != 0 { Some(0x8889_0021) } else if category > 11 { Some(0x8007_0057) } else { None };
        proptest::prop_assert_eq!(refused, expected);
        let shared = super::shared_flags(flags);
        proptest::prop_assert_eq!(shared.is_none(), flags & 0x8FFB_FFFF == 0);
    }

    #[test]
    fn negative_lengths_have_the_top_bit(length: u64) {
        proptest::prop_assert_eq!(negative(length), length >> 63 == 1);
    }
}
