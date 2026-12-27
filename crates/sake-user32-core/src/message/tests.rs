use proptest::prelude::*;
use sake_geom::Point;
use sake_winapi::word::Word;

use super::{Msg, TickCount, narrow, signed};

fn word() -> impl Strategy<Value = u64> {
    prop_oneof![any::<u64>(), any::<u32>().prop_map(u64::from), any::<i32>().prop_map(|value| i64::from(value).cast_unsigned()), Just(0), Just(u64::MAX)]
}

proptest! {
    #[test]
    fn messages_round_trip_their_bytes(hwnd: u32, message: u32, wparam in word(), lparam in word(), time: u32, x: i32, y: i32) {
        let msg = Msg { hwnd, message, wparam, lparam, time: TickCount::from_guest(time), pt: Point { x, y } };
        let narrowed = msg.to_bytes(Word::Narrow);
        prop_assert_eq!(narrowed.len(), Msg::NARROW_LEN);
        let low = |value: u64| value & u64::from(u32::MAX);
        prop_assert_eq!(Msg::from_bytes(Word::Narrow, &narrowed), Some(Msg { wparam: low(wparam), lparam: signed(u32::try_from(low(lparam)).unwrap()), ..msg }));
        let wide = msg.to_bytes(Word::Wide);
        prop_assert_eq!(wide.len(), Msg::len(Word::Wide));
        prop_assert_eq!(Msg::from_bytes(Word::Wide, &wide), Some(msg));
        prop_assert_eq!(Msg::from_bytes(Word::Wide, &narrowed), None);
    }

    #[test]
    fn narrowed_words_keep_their_values(value in word()) {
        let fits = u32::try_from(value).is_ok() || i32::try_from(value.cast_signed()).is_ok();
        match narrow(value) {
            Ok(low) => {
                prop_assert!(fits);
                prop_assert!(u64::from(low) == value || i64::from(low.cast_signed()).cast_unsigned() == value);
            }
            Err(_) => prop_assert!(!fits),
        }
        if let Ok(low) = u32::try_from(value) {
            prop_assert_eq!(narrow(signed(low)).ok(), Some(low));
            prop_assert_eq!(signed(low).cast_signed(), i64::from(low.cast_signed()));
        }
    }
}
