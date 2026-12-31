//! 装置の表。

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::{Waited, WaveDecks};
use crate::unit::Unit;
use crate::wave::deck::Deck;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn the_table_finds_what_it_keeps(id in 1_u32..50, once: bool) {
        let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let mut table: WaveDecks<u8> = WaveDecks::default();
        let mut deck = Deck::new(thread, String::from("Se"), None);
        deck.once = once;
        table.insert(id, deck);
        prop_assert!(table.open(id));
        prop_assert_eq!(table.ids(), vec![id]);
        prop_assert_eq!(table.named("sE"), Some((id, thread)));
        prop_assert_eq!(table.named("other"), None);
        prop_assert_eq!(table.owner(id), Some(thread));
        prop_assert_eq!(table.file(id), None);
        prop_assert_eq!(table.unit(id), Some(Unit::Millis));
        prop_assert_eq!(table.auto_opened(id), once);
        prop_assert_eq!(table.decks_mut().map(|(id, _)| id).collect::<Vec<_>>(), vec![id]);
        table.wait(thread, Waited::Close(id));
        prop_assert_eq!(table.take_wait(thread), Some(Waited::Close(id)));
        prop_assert!(table.remove(id).is_some());
        prop_assert!(!table.open(id));
    }
}
