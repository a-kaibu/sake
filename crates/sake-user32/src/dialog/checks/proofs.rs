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

/// 任意の値: 符号付きの -2147483648 は "-0"。他は '-' の印と数字の値から元の値が戻り、'-' は符号付きの負の数だけに付く。
#[kani::proof]
fn user_dialog_item_spelling() {
    let (value, signed): (u32, bool) = (kani::any(), kani::any());
    let (negative, digits) = spelled(value, signed);
    assert!(negative == (signed && value.cast_signed() < 0));
    if signed && value == i32::MIN.cast_unsigned() {
        assert!(negative && digits == 0);
    } else {
        assert!(value == if negative { digits.wrapping_neg() } else { digits });
    }
}
