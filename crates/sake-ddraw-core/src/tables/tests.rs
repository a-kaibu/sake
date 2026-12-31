use proptest::prelude::*;

use super::with_transform;

proptest! {
    #[test]
    fn ddraw_the_hardware_caps_keep_the_other_bytes(caps in proptest::collection::vec(any::<u8>(), 236), at in 3usize..236) {
        let out = with_transform(&caps);
        prop_assert_eq!(out.get(at), caps.get(at));
    }
}
