//! D3DPRESENT_PARAMETERS の性質の試験。

use super::{Defaults, Present, refused};
use proptest::prelude::{Just, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 規則の境目の近くの小さい値と、任意の値。
fn word() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..5, Just(21), Just(22), Just(75), Just(80), any::<u32>()]
}

/// 受ける設定と拒む設定の両方が出る十四語。
fn words() -> impl Strategy<Value = [u32; 14]> {
    proptest::array::uniform14(word())
}

/// 受ける設定の十四語。
fn accepted() -> impl Strategy<Value = [u32; 14]> {
    (any::<[u32; 2]>(), prop_oneof![Just(0u32), Just(21), Just(22)], (1u32..3, 0u32..4), any::<[u32; 3]>())
        .prop_map(|([width, height], format, (swap, count), [window, flags, interval])| [width, height, format, count, 0, 0, swap, window, 1, 1, 80, flags, 0, interval])
}

proptest! {
    #[test]
    fn accepted_words_round_trip(words in accepted()) {
        let present = Present::from_words(words);
        prop_assert_eq!(present.map(Present::words), Some(words));
    }

    #[test]
    fn whatever_is_accepted_is_written_back(words in words()) {
        if let Some(present) = Present::from_words(words) {
            prop_assert_eq!(present.words(), words);
        }
    }

    #[test]
    fn settling_fills_only_zeros_and_is_idempotent(words in accepted(), width in 1u32.., height in 1u32.., window in any::<u32>()) {
        let defaults = Defaults { width, height, format: 22 };
        let Some(present) = Present::from_words(words) else { return Ok(()) };
        let settled = present.settled(defaults);
        prop_assert_eq!(settled.settled(Defaults { width: 7, height: 7, format: 21 }), settled);
        prop_assert!(settled.width != 0 && settled.height != 0 && settled.format != 0 && settled.count != 0);
        prop_assert_eq!(settled.onto(window).window, window);
        prop_assert_eq!(settled.onto(present.window), settled);
    }

    #[test]
    fn an_accepted_chain_is_not_refused(words in accepted()) {
        prop_assert!(!refused(&words) || words[6] == 3);
    }
}
