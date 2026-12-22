//! CLSIDFromString の波括弧の GUID の読み方 (`braced`) の、文字の列の全ての値についての性質。答えと最後のエラーの Windows
//! 実機との照合は guest/clsidprog.c の縦断試験。

use super::{CLOSE, DASH, PARTS, braced, digit};

/// 十六進の桁は 0-9・A-F・a-f だけで、値は並びの順。
#[kani::proof]
#[kani::unwind(1)]
fn ole_clsid_hex_digit() {
    let unit: u16 = kani::any();
    let expected = match unit {
        0x30..=0x39 => Some(u32::from(unit) - 0x30),
        0x41..=0x46 => Some(u32::from(unit) - 0x41 + 10),
        0x61..=0x66 => Some(u32::from(unit) - 0x61 + 10),
        _ => None,
    };
    assert_eq!(digit(unit), expected);
}

/// 任意の 38 単位で、書く長さは最初に崩れた部品の位置、全体の正しさは全ての部品と `}`。
#[kani::proof]
#[kani::unwind(12)]
fn ole_clsid_braced() {
    let text: [u16; 38] = kani::any();
    let read = braced(&text);
    let hex = |start: usize, len: usize| (start..start + len).all(|at| digit(text[at]).is_some());
    let mut expected = 16;
    for (start, len, dash, at) in PARTS {
        if expected == 16 && !(hex(start, len) && (!dash || text[start + len] == DASH)) {
            expected = at;
        }
    }
    if !(hex(1, 8) && text[9] == DASH) {
        expected = 4;
    }
    assert_eq!(read.written, expected);
    assert_eq!(read.whole, expected == 16 && text[37] == CLOSE);
    if let (true, Some(high), Some(low)) = (expected == 16, digit(text[35]), digit(text[36])) {
        assert_eq!(u32::from(read.id[15]), high * 16 + low);
    }
}
