use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{msg_close, msg_get_param, store_close};
use crate::store::Opening;
use crate::store::fixture::{OUTPUT, SIZE, World};

proptest! {
    /// 大きさを聞いた後は、足りる大きさなら書け、足りなければ MORE_DATA。閉じたものは二度閉じられない。
    #[test]
    fn a_parameter_is_read_once_it_fits(short in 0_u32..4) {
        let mut world = World::new();
        let message = Va::new(world.open(Opening::Message));
        let kind = Flags(5);
        let sized = msg_get_param(world.view(), (message, kind, Flags(0), Va::new(0), Va::new(SIZE))).unwrap();
        prop_assert_eq!(sized.value, 1);
        let needed = world.word(SIZE);
        prop_assert!(needed >= 4);
        world.put(SIZE, short);
        let refused = msg_get_param(world.view(), (message, kind, Flags(0), Va::new(OUTPUT), Va::new(SIZE))).unwrap();
        prop_assert_eq!((refused.value, refused.error), (0, Some(WinError::MORE_DATA)));
        prop_assert_eq!(world.word(SIZE), needed);
        let read = msg_get_param(world.view(), (message, kind, Flags(0), Va::new(OUTPUT), Va::new(SIZE))).unwrap();
        prop_assert_eq!(read.value, 1);
        prop_assert_eq!(msg_close(world.view(), (message,)).unwrap().value, 1);
        prop_assert!(msg_close(world.view(), (message,)).is_err());
        let store = Va::new(world.open(Opening::Store));
        prop_assert!(store_close(world.view(), (store, Flags(1))).is_err());
        prop_assert_eq!(store_close(world.view(), (store, Flags(0))).unwrap().value, 1);
        prop_assert!(store_close(world.view(), (store, Flags(0))).is_err());
    }
}
