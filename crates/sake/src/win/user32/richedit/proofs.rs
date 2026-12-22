//! RichEdit のクラスの WNDCLASSEXA の語 (`class_info_words`) の性質。Windows 実機との照合は guest/richedit.c の縦断試験。

use super::text::{format_bytes, rows};
use super::{CLASS_BACKGROUND, CLASS_STYLE, class_info_words};

/// 様式・手続き・追加のバイト・背景・名前はそれぞれの欄 (0・1・3・7・9 番目の語) に入り、モジュール・アイコン・カーソル・
/// メニュー・クラスの追加のバイト・小さなアイコンは 0。
#[kani::proof]
#[kani::unwind(7)]
fn rich_class_info_words() {
    let proc_addr: u32 = kani::any();
    let window_extra: u32 = kani::any();
    let name: u32 = kani::any();
    let words = class_info_words(proc_addr, window_extra, name);
    assert_eq!(words[0], CLASS_STYLE);
    assert_eq!(words[1], proc_addr);
    assert_eq!(words[3], window_extra);
    assert_eq!(words[7], CLASS_BACKGROUND);
    assert_eq!(words[9], name);
    for index in [2usize, 4, 5, 6, 8, 10] {
        assert_eq!(words[index], 0);
    }
}

/// 日本語 (128) の行は、文字の高さに、その 15 % との差が半画素以下の余白を上と下に足し、他の組の行は文字の高さのまま。文字の高さは 16 ビット。
#[kani::proof]
#[kani::unwind(1)]
fn user_rich_rows() {
    let (charset, text): (u8, u16) = (kani::any(), kani::any());
    let placed = rows(charset, i64::from(text));
    assert_eq!(placed.height, i64::from(text) + 2 * placed.above);
    if charset == 128 {
        let off = 100 * placed.above - 15 * i64::from(text);
        assert!((-50..=50).contains(&off));
    } else {
        assert_eq!(placed.above, 0);
    }
}

/// CHARFORMATA は、LOGFONTA の太さが 400 で飾りが無いときだけでき、高さは twip、文字の組・幅の種類・名前は LOGFONTA のバイトそのまま。
#[kani::proof]
#[kani::unwind(61)]
fn user_rich_format() {
    let mut logfont = [0u8; 60];
    let [height, weight]: [i16; 2] = kani::any();
    let [italic, underline, strike_out, charset, pitch, letter]: [u8; 6] = kani::any();
    let place: usize = kani::any();
    kani::assume(place < 32);
    logfont[..4].copy_from_slice(&i32::from(height).to_le_bytes());
    logfont[16..20].copy_from_slice(&i32::from(weight).to_le_bytes());
    logfont[20..24].copy_from_slice(&[italic, underline, strike_out, charset]);
    logfont[27] = pitch;
    logfont[28 + place] = letter;
    let plain = weight == 400 && [italic, underline, strike_out] == [0; 3];
    match format_bytes(&logfont) {
        None => assert!(!plain),
        Some(bytes) => {
            assert!(plain);
            assert_eq!(bytes[..4], 60u32.to_le_bytes());
            assert_eq!(bytes[12..16], (u32::from(height.unsigned_abs()) * 15).to_le_bytes());
            assert_eq!((bytes[24], bytes[25], bytes[26 + place]), (charset, pitch, letter));
        }
    }
}
