use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{context_property, name_string, name_to_text};
use crate::store::Opening;
use crate::store::fixture::{OUTPUT, SIZE, World};

proptest! {
    /// 入れ物の長さに収まるだけの名前を書き、持たない性質は CRYPT_E_NOT_FOUND。X.509 でない符号化は断る。
    #[test]
    fn a_name_fits_the_room(room in 1_u32..32, encoding in 2_u32..16) {
        let mut world = World::new();
        let store = world.open(Opening::Store);
        let context = Va::new(world.first(store));
        let simple = Flags(4);
        let needed = name_string(world.view(), (context, simple, Flags(0), Va::new(0), Va::new(0), Flags(0))).unwrap().value;
        let written = name_string(world.view(), (context, simple, Flags(0), Va::new(0), Va::new(OUTPUT), Flags(room))).unwrap().value;
        prop_assert_eq!(written, needed.min(room));
        let sha1 = context_property(world.view(), (context, Flags(3), Va::new(0), Va::new(SIZE))).unwrap();
        prop_assert_eq!((sha1.value, world.word(SIZE)), (1, 20));
        let missing = context_property(world.view(), (context, Flags(11), Va::new(0), Va::new(SIZE))).unwrap();
        prop_assert_eq!(missing.error, Some(WinError::CRYPT_NOT_FOUND));
        prop_assert!(name_to_text(world.view(), (Flags(encoding), Va::new(0x20), Flags(3), Va::new(0), Flags(0))).is_err());
    }
}
