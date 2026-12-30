use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Operation;

use super::{EnumCertificates, FindCertificate, FreeContext};
use crate::store::Opening;
use crate::store::fixture::{BLOCK, World};

proptest! {
    /// 並べると二つの証明書があり、尽きれば CRYPT_E_NOT_FOUND。渡したものは一度だけ放せる。違う探し方は断る。
    #[test]
    fn the_certificates_are_listed_and_freed(kind in 0_u32..0x000b_0000) {
        let mut world = World::new();
        let store = world.open(Opening::Store);
        let mut context = world.first(store);
        prop_assert_eq!(context, BLOCK);
        let mut found = 1;
        while context != 0 {
            let flow = EnumCertificates::start(world.view(), (Va::new(store), Va::new(context))).unwrap();
            let answer = world.finish::<EnumCertificates>(flow);
            context = answer.value;
            if context == 0 {
                prop_assert_eq!(answer.error, Some(WinError::CRYPT_NOT_FOUND));
            } else {
                found = u32::saturating_add(found, 1);
            }
        }
        prop_assert_eq!(found, 2);
        let context = world.first(store);
        let flow = FreeContext::start(world.view(), (Va::new(context),)).unwrap();
        prop_assert_eq!(world.finish::<FreeContext>(flow).value, 1);
        prop_assert!(FreeContext::start(world.view(), (Va::new(context),)).is_err());
        let search = (Va::new(store), Flags(1), Flags(0), Flags(kind), Va::new(0x20), Va::new(0));
        prop_assert!(FindCertificate::start(world.view(), search).is_err());
    }
}
