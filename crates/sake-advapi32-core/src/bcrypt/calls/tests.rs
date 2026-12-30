use proptest::prelude::*;
use sake_winapi::args::Flags;

use super::{AlgorithmHandle, close_algorithm_provider};
use crate::bcrypt::INVALID_HANDLE;
use crate::bcrypt::fixture::{World, refused};

proptest! {
    /// 閉じた提供者のハンドルは、もう一度は閉じられない。開いていないハンドルは断る。
    #[test]
    fn a_provider_is_closed_once(flags in prop_oneof![Just(0_u32), Just(8)], other in any::<u32>()) {
        let mut world = World::new();
        let handle = world.open("SHA256", flags);
        let closed = close_algorithm_provider(world.view(), (handle, Flags(0)));
        prop_assert!(closed.is_ok());
        let again = close_algorithm_provider(world.view(), (handle, Flags(0))).unwrap();
        prop_assert_eq!(again.value, INVALID_HANDLE);
        prop_assume!(other != handle.0);
        let unknown = close_algorithm_provider(world.view(), (AlgorithmHandle(other), Flags(0)));
        prop_assert!(refused(&unknown));
    }
}
