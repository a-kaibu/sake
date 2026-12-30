use proptest::option;
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

use super::{BGRA_SUPPORT, Device, FormatUse, LATENCY, NULL_TEN, SINGLE_THREADED};
use crate::faces::Shape;
use crate::gate::Gate;

proptest! {
    /// 旗と装置の種類を尋ねる答えは、作ったときの値だけで決まる。
    #[test]
    fn a_device_answers_from_how_it_was_made(level in any::<u32>(), flags in any::<u32>(), ten in option::of(0u32..6), on in any::<bool>(), format in any::<u32>(), support in any::<u32>()) {
        let mut device = Device { level, flags, raise: 0, urgency: 0, latency: LATENCY, ten, protected: None, gate: Gate::default() };
        prop_assert_eq!(device.level(), level);
        prop_assert_eq!(device.is_ten(), ten.is_some());
        prop_assert_eq!(device.draws_bgra(), flags & BGRA_SUPPORT != 0);
        prop_assert_eq!(device.draws_nothing(), ten == Some(NULL_TEN));
        prop_assert_eq!(device.multithread(), flags & SINGLE_THREADED == 0);
        prop_assert_eq!(device.shape(), Shape::Device { ten: ten.is_some(), multithread: device.multithread() });
        prop_assert_eq!(device.protected(), ten.is_some());
        prop_assert_eq!(device.protect(on), ten.is_some());
        prop_assert_eq!(device.protected(), on);
        let answer = device.ten_support(FormatUse { format, support });
        prop_assert_eq!(answer, device.ten_support(FormatUse { format, support }));
        prop_assert!(device.vertex_slots() > 0);
    }
}
