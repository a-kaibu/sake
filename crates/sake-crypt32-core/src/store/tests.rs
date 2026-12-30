use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::fixture::{OUTPUT, World};
use super::{Opening, put};

proptest! {
    /// ハンドルは開くたびに違い、NULL の出力は書かず、他は書く。
    #[test]
    fn a_null_output_is_not_written(value in any::<u32>()) {
        let mut world = World::new();
        let store = world.open(Opening::Store);
        let message = world.state.open(Opening::Message, &[1]).unwrap();
        prop_assert_ne!(store, message);
        put(&mut world.view().guest, Va::new(0), value).unwrap();
        put(&mut world.view().guest, Va::new(OUTPUT), value).unwrap();
        prop_assert_eq!(world.word(OUTPUT), value);
        prop_assert!(put(&mut world.view().guest, Va::new(4), value).is_err());
    }
}
