use proptest::prelude::*;
use sake_cng_core::storage::SUCCESS;
use sake_winapi::args::{Capacity, Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::{BufferListAt, HandleOut};

use super::{derive_key, secret_agreement};
use crate::ncrypt::ObjectHandle;
use crate::ncrypt::fixture::{OUT, OUTPUT, RESULT, World};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3))]

    /// 二つの鍵の共有の値は、どちらの側から作っても同じ。
    #[test]
    fn both_sides_derive_the_same_value(size in 16_u32..48) {
        let mut world = World::new();
        let provider = world.provider();
        let mine = world.key(provider, "ECDH_P256");
        let theirs = world.key(provider, "ECDH_P256");
        let mut derived = Vec::new();
        for (private, public) in [(mine, theirs), (theirs, mine)] {
            let agreed = secret_agreement(world.view(), (private, public, HandleOut::from_arg(OUT), Flags(0))).unwrap();
            prop_assert_eq!(agreed.value, SUCCESS);
            let secret = ObjectHandle(world.word(OUT));
            let kdf = world.name("HASH");
            let list = BufferListAt::narrow(Va::new(0));
            let args = (secret, kdf, list, Va::new(OUTPUT), Capacity(size), Va::new(RESULT), Flags(0));
            prop_assert_eq!(derive_key(world.view(), args).unwrap().value, SUCCESS);
            let length = world.word(RESULT);
            derived.push(world.bytes(OUTPUT, length.min(size)));
        }
        prop_assert_eq!(derived.first(), derived.last());
    }
}
