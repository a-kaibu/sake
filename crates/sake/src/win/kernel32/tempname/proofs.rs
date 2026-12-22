//! 一時ファイルの名前 (`temp_name`) の形の性質。Windows 実機との照合は guest/tmpname.c の縦断試験。

use super::{temp_name, usable_number};

/// 固定位置の一桁を、表引きではなく ASCII の範囲から作る。
const fn hex_digit(digit: u8) -> u8 {
    if digit < 10 { b'0' + digit } else { b'A' + (digit - 10) }
}

/// 区切りの有無と全ての番号で、名前は区切り一つ・接頭辞の 3 バイト・0 を詰めない 16 進の大文字・`.tmp` で終わる。
#[kani::proof]
#[kani::unwind(8)]
fn temp_name_shape() {
    let number: u16 = kani::any();
    let slash: bool = kani::any();
    let dir: &[u8] = if slash { b"C:\\T\\" } else { b"C:\\T" };
    let name = temp_name(dir, b"abcd", number);
    let [lo, hi] = number.to_le_bytes();
    let [a, b, c, d] = [hi >> 4, hi & 15, lo >> 4, lo & 15].map(hex_digit);
    // 桁数ごとに長さを固定し、可変添字のループで値を読み戻さず全バイトを比べる。
    let expected: &[u8] = if hi >= 16 {
        &[b'C', b':', b'\\', b'T', b'\\', b'a', b'b', b'c', a, b, c, d, b'.', b't', b'm', b'p']
    } else if hi != 0 {
        &[b'C', b':', b'\\', b'T', b'\\', b'a', b'b', b'c', b, c, d, b'.', b't', b'm', b'p']
    } else if lo >= 16 {
        &[b'C', b':', b'\\', b'T', b'\\', b'a', b'b', b'c', c, d, b'.', b't', b'm', b'p']
    } else {
        &[b'C', b':', b'\\', b'T', b'\\', b'a', b'b', b'c', d, b'.', b't', b'm', b'p']
    };
    assert_eq!(name.as_slice(), expected);
    assert_eq!(usable_number(number), if number == 0 { 1 } else { number });
}
