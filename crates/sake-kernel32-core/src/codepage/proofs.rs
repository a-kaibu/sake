//! 1252 の表 (`western`・`western_unit`) の性質。ファイルの名前 (kernel32::path)・環境 (GetEnvironmentStringsW)・
//! FindWindowA の題がこの表で変える。Windows 実機との照合は guest/exename.c・guest/envw.c・guest/loadstr.c の縦断試験。

use super::western::{western, western_unit};

/// どのバイトも表の文字に読め、同じバイトに戻る (文字の無い 0x81・0x8D・0x8F・0x90・0x9D は同じ値の制御文字を通る)。
/// 読んだ文字は代用対にならない (名前の文字列にそのまま入る)。
#[kani::proof]
#[kani::unwind(28)]
fn codepage_western_round_trip() {
    let byte: u8 = kani::any();
    let unit = western_unit(byte);
    assert!(!(0xD800..=0xDFFF).contains(&unit));
    assert_eq!(western(unit), Some(byte));
}

/// UTF-8 の一つの文字の読み方: 読んだバイトは 1..=4 で列の中。変換できた文字は U+10FFFF 以下で代用の範囲でなく、
/// 最も短い形 (バイトの数が文字の大きさで決まる)。
#[kani::proof]
#[kani::unwind(5)]
fn codepage_utf8_decode_is_measured() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len >= 1 && len <= 4);
    let Some(read) = super::utf8::step(&bytes[..len]) else { panic!("空でない列は一つの文字を読む") };
    assert!(read.len >= 1 && read.len <= len);
    if read.invalid {
        assert_eq!(read.scalar, 0xFFFD);
    } else {
        assert!(read.scalar <= 0x10_FFFF && !(0xD800..=0xDFFF).contains(&read.scalar));
        let shortest = match read.scalar {
            0..=0x7F => 1,
            0x80..=0x7FF => 2,
            0x800..=0xFFFF => 3,
            _ => 4,
        };
        assert_eq!(read.len, shortest);
        let (units, count) = super::utf8::wide_units(read.scalar);
        assert_eq!(count, if read.scalar > 0xFFFF { 2 } else { 1 });
        if count == 2 {
            assert!((0xD800..=0xDBFF).contains(&units[0]) && (0xDC00..=0xDFFF).contains(&units[1]));
        }
    }
}

/// UTF-16 の一つの文字の UTF-8 は、組にならない代用 (EF BF BD) の他は UTF-8 として読み直すと同じ単位になる。
#[kani::proof]
#[kani::unwind(5)]
fn codepage_utf8_encode_is_measured() {
    let units: [u16; 2] = kani::any();
    let Some(char) = super::utf8::encode_step(&units) else { panic!("空でない列は一つの文字を書く") };
    let Some(read) = super::utf8::step(&char.bytes[..char.len]) else { panic!("書いたバイトは空でない") };
    assert!(!read.invalid);
    assert_eq!(read.len, char.len);
    let (again, count) = super::utf8::wide_units(read.scalar);
    if char.invalid {
        assert!((0xD800..=0xDFFF).contains(&units[0]) && char.read == 1);
        assert_eq!(read.scalar, 0xFFFD);
    } else {
        assert_eq!(count, char.read);
        assert_eq!(again[..count], units[..count]);
    }
}

/// 932 の ANSI: 任意の UTF-16 の単位が一バイトか二バイトになり (変換できなければ既定の文字)、ASCII はそのまま。
#[kani::proof]
#[kani::unwind(16)]
fn every_unit_has_japanese_bytes() {
    super::japanese_ansi_holds(kani::any());
}
