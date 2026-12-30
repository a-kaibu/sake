//! OVERLAPPED の状態と転送量の語の性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use sake_winapi::guest::Va;

use super::{Outcome, Told, low_len, offset_of, pending, words};

proptest! {
    /// 二つの語は番地の幅ずつで、下の 4 バイトが状態と転送量、残りは 0。
    #[test]
    fn the_status_and_count_fill_two_words(code in any::<u32>(), count in any::<u32>(), wide in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let bytes = words(word, Outcome { status: code, count });
        let (status, moved) = bytes.split_at(low_len(word));
        prop_assert_eq!(moved.len(), low_len(word));
        prop_assert_eq!(pending(word).len(), low_len(word));
        let apart = offset_of(word, Va::new(count & 0xffff)).get().wrapping_sub(count & 0xffff);
        prop_assert_eq!(usize::try_from(apart).ok(), Some(low_len(word).wrapping_mul(2)));
        prop_assert_eq!(status.iter().take(4).copied().collect::<Vec<u8>>(), code.to_le_bytes());
        prop_assert_eq!(moved.iter().take(4).copied().collect::<Vec<u8>>(), count.to_le_bytes());
        prop_assert!(status.iter().skip(4).chain(moved.iter().skip(4)).all(|byte| *byte == 0));
        prop_assert_eq!(Told::count(count).to_vec(), count.to_le_bytes());
    }
}
