//! 書式の旗と、足りない入れ物の切れ方の性質。Windows 実機との照合は guest/cryptenc.c と guest/cryptstep.c の縦断試験。

use super::{Cut, HASH_DATA, NO_CR, NO_CRLF, PERCENT_ESCAPE, Pieces, style};
use crate::win::error::WinError;

/// 任意の旗の語で、断るのは知らない書式か旗と、百分率にできない十六進だけ。行の終わりは二つの旗だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn crypt_encode_styles() {
    let flags: u32 = kani::any();
    let format = flags & !(NO_CRLF | NO_CR | HASH_DATA | PERCENT_ESCAPE);
    let hex = matches!(format, 4 | 5 | 0xA | 0xB | 0xC);
    match style(flags) {
        Ok(style) => {
            assert!(format <= 0xD);
            assert!(!(hex && flags & PERCENT_ESCAPE != 0));
            assert!(!style.escaped || flags & PERCENT_ESCAPE != 0);
            let units = if flags & NO_CRLF != 0 { 0 } else if flags & NO_CR != 0 { 1 } else { 2 };
            assert_eq!(style.eol.len(), units);
        }
        Err(error) => assert_eq!(error, if format <= 0xD { WinError::INVALID_DATA } else { WinError::INVALID_PARAMETER }),
    }
}

/// 任意の二つの部分と足りない大きさで、書く字は入れ物を超えず、終わりの 0 の他は文字列の先頭と同じ。
#[kani::proof]
#[kani::unwind(6)]
fn crypt_short_pieces() {
    let text: [u8; 4] = kani::any();
    let first: usize = kani::any_where(|&len: &usize| 1 <= len && len <= 3);
    let cuts = [if kani::any() { Cut::Whole } else { Cut::Anywhere }, if kani::any() { Cut::Whole } else { Cut::Anywhere }];
    let made = Pieces { text: text.to_vec(), ends: vec![(first, cuts[0]), (4, cuts[1])] };
    let capacity: usize = kani::any_where(|&capacity: &usize| capacity <= 4);
    let (bytes, length) = made.short(capacity);
    assert!(bytes.len() <= capacity);
    assert!(length == capacity || length == 5);
    for at in 0..bytes.len() {
        assert!(bytes[at] == text[at] || (at + 1 == bytes.len() && bytes[at] == 0));
    }
}
