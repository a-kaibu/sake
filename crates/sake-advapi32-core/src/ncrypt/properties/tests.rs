use proptest::prelude::*;
use sake_cng_core::storage::{INVALID_HANDLE, SUCCESS};
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::PropertyAt;

use super::{get_property, set_property};
use crate::ncrypt::ObjectHandle;
use crate::ncrypt::fixture::{INPUT, OUTPUT, RESULT, World};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    /// 鍵の名前の列は読め、NULL のハンドルは読むことも書くこともできない。
    #[test]
    fn a_property_is_read(room in 0_u32..80) {
        let mut world = World::new();
        let provider = world.provider();
        let key = world.key(provider, "ECDSA_P256");
        let name = world.name("Algorithm Name");
        let value = PropertyAt::narrow(Va::new(OUTPUT));
        let read = get_property(world.view(), (key, name, value, Capacity(room), Va::new(RESULT), Flags(0))).unwrap();
        let needed = world.word(RESULT);
        prop_assert_eq!(read.value == SUCCESS, room >= needed);
        let null = ObjectHandle(0);
        let refused = get_property(world.view(), (null, name, value, Capacity(room), Va::new(RESULT), Flags(0))).unwrap();
        prop_assert_eq!(refused.value, INVALID_HANDLE);
        let name = world.name("Length");
        let input = PropertyAt::narrow(Va::new(INPUT));
        let unset = set_property(world.view(), (null, name, input, Capacity(4), Flags(0))).unwrap();
        prop_assert_eq!(unset.value, INVALID_HANDLE);
    }
}
