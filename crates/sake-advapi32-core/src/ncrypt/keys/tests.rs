use proptest::prelude::*;
use sake_cng_core::storage::{INVALID_HANDLE, SUCCESS};
use sake_winapi::args::{Capacity, Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::{BufferListAt, HandleOut, PaddingAt};

use super::{export_key, import_key, sign_hash, verify_signature};
use crate::ncrypt::ObjectHandle;
use crate::ncrypt::fixture::{INPUT, NOTHING, OUT, OUTPUT, RESULT, World};

/// ハッシュの番地。
const HASH: u32 = 0x200;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    /// 作った鍵の署名は、書き出して読み込んだ公開鍵で確かめられ、違うハッシュでは確かめられない。NULL の鍵は INVALID_HANDLE。
    #[test]
    fn a_signature_verifies_with_the_exported_key(hash in prop::array::uniform32(any::<u8>()), flip in 0_usize..32) {
        let mut world = World::new();
        let provider = world.provider();
        let key = world.key(provider, "ECDSA_P256");
        world.put(HASH, &hash);
        let padding = PaddingAt::narrow(Va::new(0));
        let signing = (key, padding, Va::new(HASH), Capacity(32), Va::new(OUTPUT), Capacity(64), Va::new(RESULT), Flags(0));
        prop_assert_eq!(sign_hash(world.view(), signing).unwrap().value, SUCCESS);
        let kind = world.name("ECCPUBLICBLOB");
        let none = BufferListAt::narrow(Va::new(0));
        let exporting = (key, ObjectHandle(0), kind, none, Va::new(INPUT), Capacity(0x100), Va::new(RESULT), Flags(0));
        prop_assert_eq!(export_key(world.view(), exporting).unwrap().value, SUCCESS);
        let length = world.word(RESULT);
        let kind = world.name("ECCPUBLICBLOB");
        let importing = (provider, ObjectHandle(0), kind, none, HandleOut::from_arg(OUT), Va::new(INPUT), Capacity(length), Flags(0));
        prop_assert_eq!(import_key(world.view(), importing).unwrap().value, SUCCESS);
        let public = ObjectHandle(world.word(OUT));
        let check = (public, padding, Va::new(HASH), Capacity(32), Va::new(OUTPUT), Capacity(64), Flags(0));
        prop_assert_eq!(verify_signature(world.view(), check).unwrap().value, SUCCESS);
        let mut other = hash;
        other[flip] ^= 1;
        world.put(HASH, &other);
        prop_assert_ne!(verify_signature(world.view(), check).unwrap().value, SUCCESS);
        let null = (ObjectHandle(0), padding, Va::new(HASH), NOTHING, Va::new(OUTPUT), NOTHING, Flags(0));
        prop_assert_eq!(verify_signature(world.view(), null).unwrap().value, INVALID_HANDLE);
    }
}
