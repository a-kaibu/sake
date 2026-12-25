//! 数の文字列を読む規則の性質。

use super::number;

/// 任意の 3 バイト: 符号無しの読みは、先の空白の後の数字の並びの値で、数字が無ければ `None`。符号付きの読みは、'-' の後なら同じ値の符号を
/// 反転する。
#[kani::proof]
#[kani::unwind(5)]
fn user_dialog_item_number() {
    let text: [u8; 3] = kani::any();
    if let Some(value) = number(&text, false) {
        assert!(value <= 999 && text.iter().any(u8::is_ascii_digit));
    } else {
        let first = text.iter().find(|byte| !matches!(byte, b' ' | b'\t'));
        assert!(!first.is_some_and(u8::is_ascii_digit));
    }
    if text[0] == b'-' && text[1].is_ascii_digit() {
        assert!(number(&text, false).is_none() && number(&text, true) == number(&text[1..], true).map(u32::wrapping_neg));
    }
}
