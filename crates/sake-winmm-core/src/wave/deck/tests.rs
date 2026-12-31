//! 装置の状態。

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::Deck;
use crate::code::Code;
use crate::unit::Unit;
use crate::wave::play::Travel;
use crate::words::{Goal, Reach};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_new_deck_is_stopped_at_the_start(once: bool) {
        let owner = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let mut deck = Deck::new(owner, String::from("a"), None);
        deck.once = once;
        prop_assert_eq!(deck.unit, Unit::Millis);
        let stopped = matches!(deck.travel, Travel::Stopped { at: 0 });
        prop_assert!(stopped);
        let player = deck.player();
        deck.keep(player);
        prop_assert!(deck.advance(kome::Instant::from_nanos(0)).is_none());
        let reach = Reach { from: None, to: None };
        prop_assert_eq!(deck.range(reach, kome::Instant::from_nanos(0)), Err(Code::UnsupportedFunction));
        prop_assert_eq!(deck.goal(Goal::Start), Err(Code::UnsupportedFunction));
    }
}
