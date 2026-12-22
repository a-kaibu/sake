//! 8.3 の形の見分け方の証明。Windows 実機との照合は guest/searchpath.c の縦断試験。

use super::short_shaped;

/// 13 単位までの全ての名前で、答えは点の位置と文字の種類だけから数えた見本と同じ。
#[kani::proof]
#[kani::unwind(15)]
fn short_name_shapes() {
    let units: [u16; 13] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= 13);
    let name = &units[..length];
    let mut dot = length;
    let mut legal = true;
    for at in (0..length).rev() {
        let unit = units[at];
        if unit == 0x2E {
            dot = at;
        }
        let printable = unit > 0x20 && unit < 0x7F;
        let special = matches!(unit, 0x22 | 0x2A..=0x2C | 0x2F | 0x3A..=0x3F | 0x5B..=0x5D | 0x7C);
        legal &= printable && !special;
    }
    let mut dots = 0;
    for at in 0..length {
        dots += usize::from(units[at] == 0x2E);
    }
    let extension = length - dot;
    let expected = legal && dots <= 1 && dot >= 1 && dot <= 8 && extension != 1 && extension <= 4;
    assert!(short_shaped(name) == expected);
}
