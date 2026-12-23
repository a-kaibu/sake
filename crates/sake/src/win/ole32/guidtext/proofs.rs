//! GUID の文字列 (`text_of`) と入れ物の大きさ (`holds_text`) の性質。Windows 実機との照合は guest/guidtext.c の縦断試験。

use super::super::clsid::{BRACED_LEN, CLOSE, OPEN, braced};
use super::{PLAIN_LEN, TEXT_COUNT, equality, holds_text, plain_id, plain_text, text_of};

/// 任意の 16 バイトの GUID で、文字列は `{` で始まり `}` と 0 で終わり、CLSIDFromString・IIDFromString の読み方で元に戻る。
#[kani::proof]
#[kani::unwind(41)]
fn ole_guid_text_reads_back() {
    let id: [u8; 16] = kani::any();
    let text = text_of(&id);
    assert_eq!((text[0], text[37], text[38]), (OPEN, CLOSE, 0));
    let read = braced(&text[..BRACED_LEN]);
    assert!(read.whole);
    assert_eq!(read.id, id);
}

/// 任意の 16 バイトの GUID で、波括弧の無い文字列は 0 で終わり、大文字を含まず、読むと元に戻る。一字でも短ければ読めない。
#[kani::proof]
#[kani::unwind(41)]
fn ole_plain_text_reads_back() {
    let id: [u8; 16] = kani::any();
    let text = plain_text(&id);
    assert_eq!(text[PLAIN_LEN], 0);
    let mut units = [0u16; PLAIN_LEN];
    for at in 0..PLAIN_LEN {
        assert!(!text[at].is_ascii_uppercase());
        units[at] = u16::from(text[at]);
    }
    assert!(plain_id(&units).is_some_and(|read| u128::from_le_bytes(read) == u128::from_le_bytes(id)));
    assert!(plain_id(&units[..PLAIN_LEN - 1]).is_none());
}

/// 任意の 32 ビットの大きさで、終わりの 0 まで収まるときだけ書く (負は収まらない)。
#[kani::proof]
#[kani::unwind(1)]
fn ole_guid_text_capacity() {
    let capacity: i32 = kani::any();
    assert_eq!(holds_text(capacity), i64::from(capacity) >= i64::from(TEXT_COUNT));
}

/// 任意の二つの GUID で、答えは 16 バイトの差の論理和が 0 のときだけ 1。
#[kani::proof]
#[kani::unwind(17)]
fn ole_guid_equality() {
    let (left, right): ([u8; 16], [u8; 16]) = kani::any();
    let mut difference = 0;
    for at in 0..16 {
        difference |= left[at] ^ right[at];
    }
    assert_eq!(equality(&left, &right), u32::from(difference == 0));
}
