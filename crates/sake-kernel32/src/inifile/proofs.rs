//! 初期化ファイルの名前の照合 (`same_name`)、入れ物への入れ方 (`fit_text`・`fit_list`)、数の読み方 (`parse_int`) の
//! 性質。ファイルの読み込みと Windows 実機との照合は guest/profile.c の縦断試験。

use sake::win::cases::Kernel32Case;
use crate::inifile::fit_list;
use crate::inifile::fit_text;
use crate::inifile::parse_int;
use crate::inifile::same_name;
use sake::win::error::WinError;

/// ASCII の名前は大文字と小文字だけの違いなら同じ、他の違いがあれば違う (guest/profile.golden の width_case)。
#[kani::proof]
#[kani::unwind(4)]
fn profile_names_match_ascii_case() {
    let (a, b): ([u8; 2], [u8; 2]) = (kani::any(), kani::any());
    kani::assume(a.is_ascii() && b.is_ascii());
    let wide = |bytes: [u8; 2]| bytes.map(u16::from);
    assert_eq!(same_name(&wide(a), &wide(b)), Ok(a.eq_ignore_ascii_case(&b)));
    assert_eq!(same_name(&wide(a), &wide(a)[..1]), Ok(false));
}

/// 一つの文字列は入れば全体と 0、入らなければ `大きさ - 1` バイトと 0。一覧は入れば全体と 0、入らなければ
/// `大きさ - 2` バイトと 0 を二つ (guest/profile.golden の short・short1・keys_short・sections_short)。
#[kani::proof]
#[kani::unwind(8)]
fn profile_fit_rules() {
    let text: [u8; 3] = kani::any();
    kani::assume(text.iter().all(|byte| (1..0x80).contains(byte)));
    let size: u32 = kani::any();
    kani::assume(size <= 6);
    match fit_text(&text, size, WinError::SUCCESS, WinError::MORE_DATA) {
        Err(case) => assert!(size == 0 && case == Kernel32Case::ProfileZeroSize),
        Ok(answer) => {
            assert_eq!(answer.bytes.len() as u32, answer.answered.value + 1);
            assert_eq!(answer.bytes.last(), Some(&0));
            if size >= 4 {
                assert_eq!(answer.answered, sake::win::Answered { value: 3, error: WinError::SUCCESS });
            } else {
                assert_eq!(answer.answered, sake::win::Answered { value: size - 1, error: WinError::MORE_DATA });
            }
            assert_eq!(&answer.bytes[..answer.answered.value as usize], &text[..answer.answered.value as usize]);
        }
    }
    let names = [text[..1].to_vec(), text[1..].to_vec()];
    match fit_list(&names, size) {
        Err(case) => assert!(size < 2 && case == Kernel32Case::ProfileListBufferUnder2),
        Ok(answer) => {
            // 並べた列は 名前 0 名前 名前 0 の 5 バイト。
            if size >= 6 {
                assert_eq!(answer.answered, sake::win::Answered { value: 5, error: WinError::SUCCESS });
                assert_eq!(answer.bytes.len(), 6);
            } else {
                assert_eq!(answer.answered, sake::win::Answered { value: size - 2, error: WinError::MORE_DATA });
                assert_eq!(answer.bytes.len() as u32, size);
                assert_eq!(&answer.bytes[answer.bytes.len() - 2..], &[0, 0]);
            }
        }
    }
}

/// 数字だけの 10 進の値はその数、`-` の付いた値はその 2 の補数、数字で始まらない値は 0、`0x` は 16 進
/// (guest/profile.golden の i.*)。
#[kani::proof]
#[kani::unwind(6)]
fn profile_int_rules() {
    let digits: [u8; 3] = kani::any();
    kani::assume(digits.iter().all(u8::is_ascii_digit));
    let number = digits.iter().fold(0u32, |n, d| n * 10 + u32::from(d - b'0'));
    let wide = |bytes: &[u8]| bytes.iter().map(|b| u16::from(*b)).collect::<Vec<u16>>();
    assert_eq!(parse_int(&wide(&digits)), Ok(number));
    assert_eq!(parse_int(&wide(&[b'-', digits[0], digits[1], digits[2]])), Ok(number.wrapping_neg()));
    let letter: u8 = kani::any();
    kani::assume(letter.is_ascii_alphabetic() || letter == b' ');
    assert_eq!(parse_int(&wide(&[letter, digits[0]])), Ok(0));
    let hex: u8 = kani::any();
    kani::assume(hex.is_ascii_hexdigit());
    assert_eq!(parse_int(&wide(&[b'0', b'x', hex])), Ok(char::from(hex).to_digit(16).unwrap_or(0)));
}
