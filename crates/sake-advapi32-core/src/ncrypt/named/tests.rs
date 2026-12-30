use proptest::prelude::*;
use sake_cng_core::storage::SUCCESS;
use sake_winapi::args::{Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, WordOut};
use sake_winapi::step::{Operation, Step};

use super::{EnumKeys, open_key};
use crate::ncrypt::ObjectHandle;
use crate::ncrypt::fixture::{OTHER_NAME, OUT, OUTPUT, RESULT, World};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    /// 仕上げた名前の付いた鍵は開け、NULL の提供者には開けない。一覧は状態の番地のヒープを頼むところから始まる。
    #[test]
    fn a_named_key_opens(name in "[a-z]{1,12}") {
        let mut world = World::new();
        let provider = world.provider();
        let algorithm = world.name_to(OTHER_NAME, "ECDSA_P256");
        let key_name = world.name(&name);
        let create = (provider, HandleOut::from_arg(OUT), algorithm, key_name, Flags(0), Flags(0));
        prop_assert_eq!(crate::ncrypt::keys::create_persisted_key(world.view(), create).unwrap().value, SUCCESS);
        let created = ObjectHandle(world.word(OUT));
        prop_assert_eq!(crate::ncrypt::keys::finalize_key(world.view(), (created, Flags(0))).unwrap().value, SUCCESS);
        let opened = open_key(world.view(), (provider, HandleOut::from_arg(OUT), key_name, Flags(0), Flags(0))).unwrap();
        prop_assert_eq!(opened.value, SUCCESS);
        let null = open_key(world.view(), (ObjectHandle(0), HandleOut::from_arg(OUT), key_name, Flags(0), Flags(0))).unwrap();
        prop_assert_ne!(null.value, SUCCESS);
        let out = WordOut::from_arg(OUTPUT);
        let state = WordOut::from_arg(RESULT);
        let flow = EnumKeys::start(world.view(), (provider, Va::new(0), out, state, Flags(0))).unwrap();
        prop_assert!(matches!(flow, Step::Ask(..)));
    }
}
