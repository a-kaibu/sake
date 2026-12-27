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
    assert_eq!(flags(0x0001_0001), Flagged::Refused(0x8007_0057));
    assert_eq!(flags(0x0040_0008), Flagged::Refused(0x8889_0021));
    assert_eq!(flags(0x0102_0000), Flagged::Refused(0x8007_0057));
    assert_eq!(flags(0x0102_0001), Flagged::Refused(0x8889_0021));
    assert_eq!(flags(0x8800_0001), Flagged::Refused(0x8889_0021));
}

proptest::proptest! {
    #[test]
    fn negative_lengths_have_the_top_bit(length: u64) {
        proptest::prop_assert_eq!(negative(length), length >> 63 == 1);
    }
}
