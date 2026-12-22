//! 十六進の桁の性質。Windows 実機との照合は guest/crypt*.c の縦断試験。

use super::{digits, nibble, pair};

/// 任意のバイトの二桁は、大文字にしても元のバイトに読み戻る。任意の字で、桁の値は 16 より小さい。
#[kani::proof]
#[kani::unwind(3)]
fn crypt_hex_digits() {
    let byte: u8 = kani::any();
    let written = digits(byte);
    assert_eq!(pair(&written), Some(byte));
    assert_eq!(pair(&[written[0].to_ascii_uppercase(), written[1].to_ascii_uppercase()]), Some(byte));
    let unit: u8 = kani::any();
    assert!(nibble(unit).is_none_or(|value| value < 16));
    assert_eq!(nibble(unit).is_some(), unit.is_ascii_hexdigit());
}
