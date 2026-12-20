//! 一時ファイルの名前 (`temp_name`) の形の性質。Windows 実機との照合は guest/tmpname.c の縦断試験。

use super::{temp_name, usable_number};

/// 区切りの有無と全ての番号で、名前は区切り一つ・接頭辞の 3 バイト・0 を詰めない 16 進の大文字・`.tmp` で終わる。
#[kani::proof]
#[kani::unwind(8)]
fn temp_name_shape() {
    let number: u16 = kani::any();
    let slash: bool = kani::any();
    let dir: &[u8] = if slash { b"C:\\T\\" } else { b"C:\\T" };
    let name = temp_name(dir, b"abcd", number);
    let digits = if number >= 0x1000 { 4 } else if number >= 0x100 { 3 } else if number >= 0x10 { 2 } else { 1 };
    assert_eq!(name.len(), 5 + 3 + digits + 4);
    assert!(name[4] == b'\\' && name[5] == b'a' && name[6] == b'b' && name[7] == b'c');
    let mut value: u32 = 0;
    for at in 8..8 + digits {
        let byte = name[at];
        assert!(byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte));
        value = value * 16 + u32::from(if byte.is_ascii_digit() { byte - b'0' } else { byte - b'A' + 10 });
    }
    assert_eq!(value, u32::from(number));
    assert!(name.ends_with(b".tmp"));
    assert_eq!(usable_number(number), if number == 0 { 1 } else { number });
}
