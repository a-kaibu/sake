//! 装置への命令。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ThreadId};
use proptest::prelude::*;

use super::*;
use crate::unit::Unit;
use crate::words::{Reach, Track};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_commands_act_on_the_deck(id in 1_u32..50, item in 1_u32..8, value: u32, window in proptest::option::of(1_u32..9)) {
        let thread = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let mut decks: WaveDecks<u8> = WaveDecks::default();
        let mut opened = Deck::new(thread, String::from("se"), None);
        opened.ended = Some(ObjectId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        decks.insert(id, opened);
        let mut effects = Effects::default();
        let now = Instant::ZERO;
        let modes = Modes { notify: window.map(Hwnd), wait: true };
        let none = Reach { from: None, to: None };
        let played = run(&mut decks, id, WaveCommand::Play(none), modes, now, &mut effects);
        if window.is_some() {
            prop_assert_eq!(played, Err(refused(MciCase::UnmeasuredMciNotify)));
        } else {
            prop_assert!(played.is_ok());
        }
        prop_assert_eq!(run(&mut decks, id, WaveCommand::SetUnit(Unit::Samples), Modes::default(), now, &mut effects), Ok(Outcome::Done(Ok(()))));
        prop_assert_eq!(decks.unit(id), Some(Unit::Samples));
        prop_assert_eq!(run(&mut decks, id, WaveCommand::Capability(value), Modes::default(), now, &mut effects), Ok(Outcome::Value(value)));
        let status = run(&mut decks, id, WaveCommand::Status(item, Track::Whole), Modes::default(), now, &mut effects);
        if item == status::STATUS_LENGTH {
            prop_assert_eq!(status, Ok(Outcome::Done(Err(Code::UnsupportedFunction))));
        } else {
            prop_assert_eq!(status, Err(refused(MciCase::EmptyWaveDevice)));
        }
        let mut effects = Effects::default();
        prop_assert_eq!(run(&mut decks, id, WaveCommand::Close, Modes::default(), now, &mut effects), Ok(Outcome::Done(Ok(()))));
        prop_assert!(!decks.open(id));
        prop_assert!(matches!(effects.0.last(), Some(Effect::Release(_))));
        prop_assert!(close(&mut decks, id, now, &mut effects).is_err());
    }
}
