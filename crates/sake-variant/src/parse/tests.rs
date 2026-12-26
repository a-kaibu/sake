//! 読み方の性質。Windows 実機との照合は guest/varparse.c などの縦断試験。

use super::Limits;
use super::{Parsed, parse};
use crate::locale::Locale;
use proptest::prelude::*;
use sake_mem::guest::host_len;

proptest! {
    /// どんな文字列と旗と入る桁の数でも、使った文字は文字列の長さまで、書く桁は入る数か 1 まで、cDig は書く桁の数まで。
    #[test]
    fn stays_inside_the_text_and_the_room(text in "[ 0-9a-hA-H&oO+\\-().,$]{0,24}", allowed in 0u32..0x2000, room in 0u32..8) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let Parsed { digits, count, used, .. } = parse(&units, Locale::English, Limits { allowed, room });
        prop_assert!(host_len(used) <= units.len());
        prop_assert!(digits.len() <= host_len(room.max(1)));
        prop_assert!(host_len(count) <= digits.len());
        prop_assert_eq!(count == 0, digits.is_empty());
    }
}
