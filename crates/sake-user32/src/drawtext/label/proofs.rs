//! DrawTextA の測る形の決まりの、全ての値についての性質。

use super::plain;

/// 測れる文字は、空でなく、改行・タブ・終わりの 0・`&` のどれも含まない。長さ 3 までの全てのバイト。
#[kani::proof]
#[kani::unwind(5)]
fn user_measured_text_plain() {
    let bytes: [u8; 3] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let text = &bytes[..len];
    let special = |byte: u8| byte < 0x20 || byte == 0x7F || byte == 0x26;
    let expected = len != 0 && !(len > 0 && special(bytes[0])) && !(len > 1 && special(bytes[1])) && !(len > 2 && special(bytes[2]));
    assert!(plain(text) == expected);
}
