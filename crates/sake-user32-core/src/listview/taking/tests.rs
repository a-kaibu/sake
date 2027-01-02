use proptest::prelude::{prop_assert_eq, prop_assert_ne, proptest};

use super::{Taking, taking};

proptest! {
    #[test]
    fn only_reading_keeps_the_picture(message in 0u32..0x2000) {
        let changes = [0x000B, 0x0030, 0x0201, 0x1003, 0x1006, 0x1008, 0x100F, 0x101B, 0x101E, 0x102B, 0x1036, 0x104C, 0x104D];
        if changes.contains(&message) {
            prop_assert_ne!(taking(message), Taking::Keeps);
        }
        if matches!(message, 0x0005 | 0x000F | 0x0014 | 0x1004) {
            prop_assert_eq!(taking(message), Taking::Keeps);
        }
    }

    #[test]
    fn columns_and_order_are_deferred(message in 0u32..0x2000) {
        let deferred = [0x101B, 0x101C, 0x102F, 0x1030, 0x103A, 0x1061];
        prop_assert_eq!(taking(message) == Taking::Deferred, deferred.contains(&message));
    }
}
