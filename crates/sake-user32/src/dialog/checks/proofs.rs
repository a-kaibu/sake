//! 数の文字列を読み書きする規則の性質。

use super::{number, spelled};

/// 任意の 3 バイト: 読み切れた印が立てば、終わりの 0 の前は空白の後の数字だけ。空白の続かない '-' の後の符号付きの読みは、残りの値の符号を反転する。
#[kani::proof]
#[kani::unwind(5)]
fn user_dialog_item_number() {
    let text: [u8; 3] = kani::any();
    let (value, whole) = number(&text, false);
    if whole {
        let written = text.iter().take_while(|byte| **byte != 0).skip_while(|byte| **byte == b' ');
        assert!(value <= 999 && written.clone().count() > 0 && written.clone().all(u8::is_ascii_digit));
    }
    if text[0] == b'-' && text[1] != b' ' {
        assert!(number(&text, false) == (0, false));
        let (rest, rest_whole) = number(&text[1..], true);
        assert!(number(&text, true) == (rest.wrapping_neg(), rest_whole));
    }
}

/// 符号付きの -2147483648 だけが "-0" で、他の値は 10 進の文字列を読むと元に戻る。
#[kani::proof]
#[kani::unwind(12)]
fn user_dialog_item_spelling() {
    let value: u32 = kani::any();
    kani::assume(value < 1000 || value == i32::MIN.cast_unsigned());
    let text = spelled(value, true);
    if value == i32::MIN.cast_unsigned() {
        assert!(text.as_bytes() == b"-0");
    } else {
        assert!(number(text.as_bytes(), true) == (value, true));
    }
}
