//! DrawTextA の測る形の決まりの、全ての値についての性質。

use super::{measured, plain};

/// 左上はそのままで、右下との差が文字の大きさ。任意の座標と大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_measured_text_rect() {
    let (left, top): (i32, i32) = (kani::any(), kani::any());
    let size: (i32, i32) = (kani::any(), kani::any());
    let [l, t, r, b] = measured(left, top, size);
    assert!((l, t) == (left, top));
    assert!((r.wrapping_sub(l), b.wrapping_sub(t)) == size);
}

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
