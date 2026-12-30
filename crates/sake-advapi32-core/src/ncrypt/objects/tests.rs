use proptest::prelude::*;
use sake_cng_core::storage::{INVALID_HANDLE, INVALID_PARAMETER, NULL_REF, SUCCESS};
use sake_winapi::args::{Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;

use super::{delete_key, free_object, is_alg_supported, is_key_handle, open_storage_provider};
use crate::ncrypt::ObjectHandle;
use crate::ncrypt::fixture::{OUT, World, refused};

proptest! {
    /// 提供者は一度だけ放せて、鍵でないハンドルは鍵と答えない。NULL の引数は決まった答え。
    #[test]
    fn a_provider_is_freed_once(other in 0x1000_u32..0x2000) {
        let mut world = World::new();
        let provider = world.provider();
        prop_assert_eq!(is_key_handle(world.view(), (provider,)).unwrap().value, 0);
        let null_out = open_storage_provider(world.view(), (HandleOut::from_arg(0), Va::new(0), Flags(0))).unwrap();
        prop_assert_eq!(null_out.value, INVALID_PARAMETER);
        let null_name = is_alg_supported(world.view(), (provider, Va::new(0), Flags(0))).unwrap();
        prop_assert_eq!(null_name.value, NULL_REF);
        let name = world.name("RSA");
        let null_provider = is_alg_supported(world.view(), (ObjectHandle(0), name, Flags(0))).unwrap();
        prop_assert_eq!(null_provider.value, INVALID_HANDLE);
        prop_assert_eq!(free_object(world.view(), (provider,)).unwrap().value, SUCCESS);
        prop_assume!(other != provider.0);
        let unknown = free_object(world.view(), (ObjectHandle(other),));
        prop_assert!(refused(&unknown));
        prop_assert!(world.word(OUT) != 0);
    }

    /// 消した鍵は鍵でなく、二度は消せない。
    #[test]
    fn a_deleted_key_is_gone(flags in prop_oneof![Just(0_u32), Just(0x40)]) {
        let mut world = World::new();
        let provider = world.provider();
        let key = world.key(provider, "ECDSA_P256");
        prop_assert_eq!(is_key_handle(world.view(), (key,)).unwrap().value, 1);
        prop_assert_eq!(delete_key(world.view(), (key, Flags(flags))).unwrap().value, SUCCESS);
        prop_assert_eq!(is_key_handle(world.view(), (key,)).unwrap().value, 0);
        prop_assert_ne!(delete_key(world.view(), (key, Flags(flags))).unwrap().value, SUCCESS);
    }
}
