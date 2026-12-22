//! 一時ファイルの名前 (`temp_name`) の形の性質。Windows 実機との照合は guest/tmpname.c の縦断試験。

use super::{temp_name, usable_number};

/// 固定位置の一桁を、式ではなく表から作る。
const fn hex_digit(digit: u8) -> u8 {
    b"0123456789ABCDEF"[digit as usize]
}

// The pinned fixture makes the longest spelling 16 bytes. Keep these
// assertions unrolled so the proof does not depend on a memcmp loop.
macro_rules! for_each_name_byte {
    ($name:ident, $expected:ident; $($index:expr),+ $(,)?) => {
        $(assert_eq!($name.get($index).copied(), $expected.get($index).map(|byte| u16::from(*byte)));)+
    };
}

/// 区切りの有無と全ての番号で、名前は区切り一つ・接頭辞の 3 バイト・0 を詰めない 16 進の大文字・`.tmp` で終わる。
#[kani::proof]
#[kani::unwind(8)]
fn temp_name_shape() {
    let number: u16 = kani::any();
    let slash: bool = kani::any();
    let dir = [0x43, 0x3A, 0x5C, 0x54, 0x5C];
    let name = temp_name(if slash { &dir } else { &dir[..4] }, &[0x61, 0x62, 0x63, 0x64], number);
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
    // Slice equality calls memcmp, whose loop is longer than this proof's bound.
    // Explicit byte assertions compare the same exact shape without that loop.
    assert_eq!(name.len(), expected.len());
    assert!(name.len() <= 16);
    for_each_name_byte!(name, expected; 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    assert_eq!(usable_number(number), if number == 0 { 1 } else { number });
}
