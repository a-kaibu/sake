use proptest::prelude::*;
use sake_cng_core::storage::SUCCESS;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::PaddingAt;

use super::{decrypt, encrypt};
use crate::ncrypt::fixture::{INPUT, OUTPUT, RESULT, World};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2))]

    /// PKCS1 で暗号化したものは、復号すると元に戻る。
    #[test]
    fn what_is_encrypted_is_decrypted(plain in prop::collection::vec(any::<u8>(), 1..32)) {
        let mut world = World::new();
        let provider = world.provider();
        let key = world.key(provider, "RSA");
        world.put(INPUT, &plain);
        let length = u32::try_from(plain.len()).unwrap();
        let padding = PaddingAt::narrow(Va::new(0));
        let pkcs1 = Flags(2);
        let encrypting = (key, Va::new(INPUT), Capacity(length), padding, Va::new(OUTPUT), Capacity(0x100), Va::new(RESULT), pkcs1);
        prop_assert_eq!(encrypt(world.view(), encrypting).unwrap().value, SUCCESS);
        let sealed = world.word(RESULT);
        let decrypting = (key, Va::new(OUTPUT), Capacity(sealed), padding, Va::new(INPUT), Capacity(0x100), Va::new(RESULT), pkcs1);
        prop_assert_eq!(decrypt(world.view(), decrypting).unwrap().value, SUCCESS);
        prop_assert_eq!(world.word(RESULT), length);
        prop_assert_eq!(world.bytes(INPUT, length), plain);
    }
}
