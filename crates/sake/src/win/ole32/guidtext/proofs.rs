//! GUID の文字列 (`text_of`) と入れ物の大きさ (`holds_text`) の性質。Windows 実機との照合は guest/guidtext.c の縦断試験。

use super::super::clsid::{BRACED_LEN, CLOSE, OPEN, braced};
use super::{TEXT_COUNT, holds_text, text_of};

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

/// 任意の 32 ビットの大きさで、終わりの 0 まで収まるときだけ書く (負は収まらない)。
#[kani::proof]
#[kani::unwind(1)]
fn ole_guid_text_capacity() {
    let capacity: i32 = kani::any();
    assert_eq!(holds_text(capacity), i64::from(capacity) >= i64::from(TEXT_COUNT));
}
