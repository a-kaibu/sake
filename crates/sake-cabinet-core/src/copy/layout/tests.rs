//! 置き場と欄の位置の性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{Decrypt, Note, address, noted, places};
use crate::copy::NOTE;

proptest! {
    /// 知らせの構造体と名前の置き場は順に並んで重ならず、番地の欄は幅の大きさで書く。
    #[test]
    fn prop_places_do_not_overlap(wide in any::<bool>(), value in any::<u64>(), at in any::<u32>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let width = if wide { 8 } else { 4 };
        let held = places(word);
        let note_end = noted(Note::Error, word).wrapping_add(4);
        prop_assert!(NOTE < note_end && note_end <= held.name);
        let decrypt_end = held.decrypt.wrapping_add(Decrypt::Partial.offset(word)).wrapping_add(2);
        prop_assert!(held.name < held.previous && held.previous < held.next && held.next < held.next_disk);
        prop_assert!(held.next_disk < held.decrypt && decrypt_end <= held.previous_disk);
        prop_assert!(held.previous_disk < held.end && held.end <= 0x804);
        let written = address(at, value, word).bytes.len();
        prop_assert_eq!(written, width);
    }
}
