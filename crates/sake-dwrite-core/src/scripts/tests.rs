//! 用字系の表の試験。

use proptest::prelude::*;
use super::script_of;

/// 用字系の決まる文字と決まらない文字。
#[test]
fn scripts_come_from_the_table() {
    let same = |a: u32, b: u32| script_of(a).is_some() && script_of(a) == script_of(b);
    assert!(same(0x61, 0xE9) && same(0x410, 0x483) && same(0x3042, 0x3046) && same(0x4E00, 0x3005) && same(0x1_0400, 0x1_044F));
    assert!(!same(0x61, 0x3B1) && !same(0x3042, 0x30A2) && !same(0x61, 0x483));
    assert_eq!([0x00, 0x20, 0x31, 0xD7, 0x301, 0x3099, 0x30FC, 0xFE00, 0x378, 0x10_FFFF].map(script_of), [None; 10]);
}

proptest! {
    #[test]
    fn hiragana_letters_share_one_script(first in 0x3041_u32..=0x3096, second in 0x3041_u32..=0x3096) {
        prop_assert_eq!(script_of(first), script_of(second));
    }
}
