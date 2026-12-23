//! SID の文字の数の読み方とバイトの並びの証明 (`digit`・`number`・`bytes_of`)。文字の全体は guest/sids.c と guest/sidtext.c の縦断試験。

use super::{bytes_of, digit, number, saturated};

/// 全ての単位で、桁の値は基数より小さく、10 進の桁は 16 進でも同じ値になる。
#[kani::proof]
#[kani::unwind(1)]
fn sid_text_digits() {
    let unit: u16 = kani::any();
    let ten = digit(unit, false);
    let sixteen = digit(unit, true);
    assert!(ten.is_none_or(|value| value < 10 && sixteen == Some(value)));
    assert!(sixteen.is_none_or(|value| value < 16));
    let letter = u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_digit());
    assert_eq!(sixteen.is_some() && ten.is_none(), letter);
    let value: u64 = kani::any();
    assert_eq!(u64::from(saturated(value)), value.min(0xFFFF_FFFF));
}

/// 4 単位までの全ての並びで、数は先頭の桁の全てを読み、残りは桁で始まらず、桁が無ければ断る。
#[kani::proof]
#[kani::unwind(6)]
fn sid_text_numbers() {
    let units: [u16; 4] = kani::any();
    let marked = units[0] == 0x30 && (units[1] == 0x58 || units[1] == 0x78);
    let sixteen: bool = kani::any();
    let hex = marked || sixteen;
    let start = if marked { 2 } else { 0 };
    let mut value = 0u64;
    let mut end = start;
    while end < 4 {
        let Some(digit) = digit(units[end], hex) else { break };
        value = value * if hex { 16 } else { 10 } + u64::from(digit);
        end += 1;
    }
    match number(&units, sixteen) {
        None => assert_eq!(end, start),
        Some((read, rest)) => {
            assert!(end > start);
            assert_eq!(read, value);
            assert_eq!(rest.len(), 4 - end);
        }
    }
}

/// どの版・権限・二つの部分でも、頭の 8 バイトと部分の並びから元の値へ戻る。
#[kani::proof]
#[kani::unwind(3)]
fn sid_text_bytes() {
    let revision: u8 = kani::any();
    let authority: u64 = kani::any();
    kani::assume(authority <= 0xFFFF_FFFF_FFFF);
    let parts: [u32; 2] = kani::any();
    let Some(bytes) = bytes_of(revision, authority, &parts) else { panic!("二つの部分は断らない") };
    assert_eq!(bytes.len(), 16);
    assert_eq!((bytes[0], bytes[1]), (revision, 2));
    assert_eq!(u64::from_be_bytes([0, 0, bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]), authority);
    assert_eq!(u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]), parts[0]);
    assert_eq!(u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]), parts[1]);
}
