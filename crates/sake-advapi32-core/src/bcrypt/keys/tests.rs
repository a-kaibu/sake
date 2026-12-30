use proptest::prelude::*;
use sake_winapi::args::{Capacity, Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, PaddingAt};

use super::{KeyHandle, destroy_key, export_key, finalize_key_pair, generate_key_pair, import_key_pair, sign_hash, verify_signature};
use crate::bcrypt::SUCCESS;
use crate::bcrypt::fixture::{OUT, World, none, refused};

/// ハッシュの番地。
const HASH: u32 = 0x200;
/// 署名の番地。
const SIGNATURE: u32 = 0x300;
/// 鍵の並びの番地。
const BLOB: u32 = 0x400;
/// 大きさの出力先。
const RESULT: u32 = 0x50;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    /// 作った鍵の署名は、その公開鍵を書き出して読み込んだ鍵で確かめられ、違うハッシュでは確かめられない。壊した鍵は使えない。
    #[test]
    fn a_signature_verifies_with_the_exported_key(hash in prop::array::uniform32(any::<u8>()), flip in 0_usize..32) {
        let mut world = World::new();
        let provider = world.open("ECDSA_P256", 0);
        let generated = generate_key_pair(world.view(), (provider, HandleOut::from_arg(OUT), Capacity(256), Flags(0))).unwrap();
        prop_assert_eq!(generated.value, SUCCESS);
        let key = KeyHandle(world.word(OUT));
        let finalized = finalize_key_pair(world.view(), (key, Flags(0))).unwrap();
        prop_assert_eq!(finalized.value, SUCCESS);
        world.put(HASH, &hash);
        let (padding, _, _) = none();
        let signed = sign_hash(world.view(), (key, padding, Va::new(HASH), Capacity(32), Va::new(SIGNATURE), Capacity(64), Va::new(RESULT), Flags(0))).unwrap();
        prop_assert_eq!(signed.value, SUCCESS);
        let kind = world.name("ECCPUBLICBLOB");
        let exported = export_key(world.view(), (key, KeyHandle(0), kind, Va::new(BLOB), Capacity(0x100), Va::new(RESULT), Flags(0))).unwrap();
        prop_assert_eq!(exported.value, SUCCESS);
        let length = world.word(RESULT);
        let kind = world.name("ECCPUBLICBLOB");
        let imported = import_key_pair(world.view(), (provider, KeyHandle(0), kind, HandleOut::from_arg(OUT), Va::new(BLOB), Capacity(length), Flags(0))).unwrap();
        prop_assert_eq!(imported.value, SUCCESS);
        let public = KeyHandle(world.word(OUT));
        let check = (public, PaddingAt::narrow(Va::new(0)), Va::new(HASH), Capacity(32), Va::new(SIGNATURE), Capacity(64), Flags(0));
        let verified = verify_signature(world.view(), check).unwrap();
        prop_assert_eq!(verified.value, SUCCESS);
        let mut other = hash;
        other[flip] ^= 1;
        world.put(HASH, &other);
        let wrong = verify_signature(world.view(), check).unwrap();
        prop_assert_ne!(wrong.value, SUCCESS);
        let destroyed = destroy_key(world.view(), (public,)).unwrap();
        prop_assert_eq!(destroyed.value, SUCCESS);
        let again = destroy_key(world.view(), (public,));
        prop_assert!(refused(&again));
    }
}
