//! D3DPRESENT_PARAMETERS の検査の性質。

use proptest::prelude::*;

use super::*;
use crate::d3d8::adapter::tests::TABLES;

/// 検査を通りやすい頼みの語。
pub(crate) fn words() -> impl Strategy<Value = [u32; PRESENT]> {
    let size = prop_oneof![Just(0u32), Just(640), Just(800), Just(1000)];
    let format = prop_oneof![Just(0u32), Just(21), Just(22), Just(23)];
    (size, format, 0u32..5, 0u32..6, 0u32..2, 0u32..2, 0u32..3, prop_oneof![Just(0u32), Just(60), Just(MODE_REFRESH)]).prop_map(|(width, format, count, swap, windowed, depth, flags, refresh)| {
        let height = width.saturating_mul(3) >> 2;
        [width, height, format, count, 0, swap, 0, windowed, depth, 80, flags, refresh, 0]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn an_accepted_request_is_one_the_runtime_can_make(words in words(), purpose in prop_oneof![Just(Purpose::Device), Just(Purpose::Reset), Just(Purpose::Chain)]) {
        if let Ok(Verdict::Accepted(frame)) = settle(&TABLES, words, purpose) {
            prop_assert!(matches!(frame.format, 21 | 22));
            prop_assert_eq!(Some(frame.count), settled_count(Backs { asked: frame.count, swap: frame.swap }));
            prop_assert!(purpose != Purpose::Chain || (frame.depth.is_none() && !frame.full));
        }
        if purpose == Purpose::Chain && words[7] == 0 {
            prop_assert_eq!(settle(&TABLES, words, purpose), Err(D3d8Case::FullScreen));
        }
    }

    #[test]
    fn a_zero_refresh_is_the_listed_one(words in words()) {
        let shown = mode_refresh(words);
        prop_assert_eq!(shown, if words[11] == 0 { 64 } else { words[11] });
    }

    #[test]
    fn only_a_full_screen_565_request_is_replaced(words in words()) {
        let expected = (words[7] == 0 && words[2] == R5G6B5).then_some(X8R8G8B8);
        prop_assert_eq!(replaced_format(words), expected);
    }

    #[test]
    fn the_back_count_stays_within_the_swap_effect(asked in any::<u32>(), swap in 0u32..7) {
        let most = match swap {
            1 | 2 => Some(MOST_BACKS),
            3 | 4 => Some(1),
            _ => None,
        };
        prop_assert_eq!(settled_count(Backs { asked, swap }), most.map(|most| asked.clamp(1, most)));
    }
}
