//! 参照の表と知らせの持ち主。

use kome::{InstanceId, ObjectId};
use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn prop_the_table_counts_references(address: u32, extra in 0u32..8) {
        let mut table = Table::default();
        prop_assert!(table.add(address).is_err());
        prop_assert!(table.release(address).is_err());
        prop_assert!(table.put(address, Thing::Store).is_err());
        table.insert(address, Thing::Client);
        prop_assert!(table.put(address, Thing::Store).is_ok());
        prop_assert_eq!(table.value(address), Some(Thing::Store));
        for count in 0..extra {
            prop_assert_eq!(table.add(address).ok(), Some(count.saturating_add(2)));
        }
        for left in (0..=extra).rev() {
            let (remaining, gone) = table.release(address).expect("held");
            prop_assert_eq!(remaining, left);
            prop_assert_eq!(gone.is_some(), left == 0);
        }
        prop_assert_eq!(table.value(address), None);
    }

    #[test]
    fn prop_a_pacer_serves_its_client(client: u32, other: u32) {
        let object = ObjectId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let pacer = Pacer { client: Some(client), event: object, wake: object, beat: Beat::Still };
        prop_assert_eq!(pacer.serves(other), client == other);
        let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let mut audio = Audio::default();
        prop_assert!(!audio.paces(thread));
        audio.pacers.insert(thread, pacer);
        prop_assert!(audio.paces(thread));
    }
}
