//! バイト順と住所の文字列の規則の性質。Windows 実機の格子との照合は address/tests.rs と guest/netaddr.c の縦断試験。

use super::{ends_address, field, joined, octet_digits, radix, swapped_short};

/// 任意の 32 ビットの語で、二度入れ替えると下位の 16 ビットに戻り、上位の 16 ビットは答えに出ない。htonl は四つのバイトの逆の順。
#[kani::proof]
#[kani::unwind(1)]
fn ws2_byte_orders() {
    let value: u32 = kani::any();
    let short = swapped_short(value);
    assert!(short <= 0xFFFF);
    assert_eq!(short, (value & 0xFF) << 8 | (value >> 8) & 0xFF);
    assert_eq!(swapped_short(short), value & 0xFFFF);
    let [a, b, c, d] = value.to_le_bytes();
    assert_eq!(value.swap_bytes(), u32::from_be_bytes([a, b, c, d]));
}

/// 任意の字で、住所の後に続いて良いのは 0x09 から 0x0D と空白だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ws2_address_ends() {
    let unit: u8 = kani::any();
    assert_eq!(ends_address(unit), unit == 0x20 || (0x09 <= unit && unit <= 0x0D));
}

/// 任意の四つの部品と数 0 から 5 で、住所になるのは全ての部品がそのバイトの数に収まるときだけで、値はバイトの重みの和。
#[kani::proof]
#[kani::unwind(6)]
fn ws2_address_joined() {
    let fields: [u32; 4] = kani::any();
    let count: usize = kani::any_where(|&n: &usize| n <= 5);
    let mut fits = (1..=4).contains(&count);
    let mut sum = 0u64;
    for at in 0..4 {
        if at < count {
            // 最後の部品は残りのバイトを全て持つ。
            let last = at + 1 == count;
            let weight = 1u64 << (24 - 8 * at);
            let room = if last { weight * 256 } else { 256 };
            fits &= u64::from(fields[at]) < room;
            sum += u64::from(fields[at]) * if last { 1 } else { weight };
        }
    }
    assert_eq!(joined(fields, count).map(u64::from), fits.then_some(sum));
}

/// 任意の 4 字の部品で、読んだ長さは字の中に収まり、数字を一つは読み、続く字は基数の数字でない。4 字ではあふれないので、値は 16
/// の 4 乗より小さい。
#[kani::proof]
#[kani::unwind(6)]
fn ws2_address_field() {
    let text: [u8; 4] = kani::any();
    let (base, start) = radix(&text, 0);
    assert!(matches!((base, start), (10, 0) | (8, 1) | (16, 2)));
    let digit = |at: usize| text.get(at).is_some_and(|unit| char::from(*unit).to_digit(base).is_some());
    match field(&text, 0) {
        None => assert!(!digit(start)),
        Some((value, end)) => {
            assert!(start < end && end <= text.len());
            assert!((start..end).all(digit) && !digit(end));
            assert!(value < 0x1_0000);
        }
    }
}

/// 任意のバイトで、使う桁は先頭の 0 の無い十進で、桁の重みの和が元の値。
#[kani::proof]
#[kani::unwind(4)]
fn ws2_octet_digits() {
    let octet: u8 = kani::any();
    let (digits, used) = octet_digits(octet);
    assert!((1..=3).contains(&used));
    assert!(digits.iter().all(u8::is_ascii_digit));
    let [hundreds, tens, ones] = digits.map(|digit| u32::from(digit - b'0'));
    assert_eq!(hundreds * 100 + tens * 10 + ones, u32::from(octet));
    assert!(used == 1 || digits[3 - used] != b'0');
    assert!(digits[..3 - used].iter().all(|digit| *digit == b'0'));
}
