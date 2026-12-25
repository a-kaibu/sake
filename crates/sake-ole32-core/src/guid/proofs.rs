//! GUID の文字列の読み書き (`braced`・`text_of`・`plain_text`・`plain_id`) と入れ物の大きさの性質。Windows 実機との照合は
//! guest/clsidprog.c・guest/guidtext.c の縦断試験。

use super::{BRACED_LEN, CLOSE, DASH, OPEN, PARTS, PLAIN_LEN, TEXT_COUNT, braced, digit, equality, holds_text, plain_id, plain_text, text_of};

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

/// 任意の 16 バイトの GUID で、文字列は `{` で始まり `}` と 0 で終わり、CLSIDFromString・IIDFromString の読み方で元に戻る。
#[kani::proof]
#[kani::unwind(41)]
fn ole_guid_text_reads_back() {
    let id: [u8; 16] = kani::any();
    let text = text_of(&id);
    assert_eq!((text[0], text[37], text[38]), (OPEN, CLOSE, 0));
    let read = braced(&text[..BRACED_LEN]);
    assert!(read.whole);
    assert_eq!(read.id, id);
}

/// 任意の 16 バイトの GUID で、波括弧の無い文字列は 0 で終わり、大文字を含まず、読むと元に戻る。一字でも短ければ読めない。
#[kani::proof]
#[kani::unwind(41)]
fn ole_plain_text_reads_back() {
    let id: [u8; 16] = kani::any();
    let text = plain_text(&id);
    assert_eq!(text[PLAIN_LEN], 0);
    let mut units = [0u16; PLAIN_LEN];
    for at in 0..PLAIN_LEN {
        assert!(!text[at].is_ascii_uppercase());
        units[at] = u16::from(text[at]);
    }
    assert!(plain_id(&units).is_some_and(|read| u128::from_le_bytes(read) == u128::from_le_bytes(id)));
    assert!(plain_id(&units[..PLAIN_LEN - 1]).is_none());
}

/// 任意の 32 ビットの大きさで、終わりの 0 まで収まるときだけ書く (負は収まらない)。
#[kani::proof]
#[kani::unwind(1)]
fn ole_guid_text_capacity() {
    let capacity: i32 = kani::any();
    assert_eq!(holds_text(capacity), i64::from(capacity) >= i64::from(TEXT_COUNT));
}

/// 任意の二つの GUID で、答えは 16 バイトの差の論理和が 0 のときだけ 1。
#[kani::proof]
#[kani::unwind(17)]
fn ole_guid_equality() {
    let (left, right): ([u8; 16], [u8; 16]) = kani::any();
    let mut difference = 0;
    for at in 0..16 {
        difference |= left[at] ^ right[at];
    }
    assert_eq!(equality(&left, &right), u32::from(difference == 0));
}
