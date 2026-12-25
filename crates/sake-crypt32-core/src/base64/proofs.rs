//! Base64 の字と組の性質。Windows 実機との照合は guest/crypt*.c の縦断試験。

use super::{Alphabet, Pending, group};

/// 任意の字の組。
fn any_alphabet() -> Alphabet {
    if kani::any() { Alphabet::Standard } else { Alphabet::Url }
}

/// 任意の 6 ビットの値と任意の字で、書いた字は同じ値に読み戻り、読める字は同じ字に書き戻る。
#[kani::proof]
#[kani::unwind(1)]
fn crypt_base64_units() {
    let alphabet = any_alphabet();
    let value: u32 = kani::any();
    assert_eq!(alphabet.value(alphabet.unit(value)), Some(value & 0x3F));
    let unit: u8 = kani::any();
    if let Some(value) = alphabet.value(unit) {
        assert!(value < 64);
        assert_eq!(alphabet.unit(value), unit);
    }
}

/// 任意の 1 から 3 バイトの組は、バイトの数より一つ多い字になり、その字を読むと元のバイトに戻る。
#[kani::proof]
#[kani::unwind(6)]
fn crypt_base64_groups() {
    let alphabet = any_alphabet();
    let bytes: [u8; 3] = kani::any();
    let len: usize = kani::any_where(|&len: &usize| 1 <= len && len <= 3);
    let units = group(&bytes[..len], alphabet);
    let mut out = Vec::with_capacity(4);
    let mut pending = Pending::default();
    let mut count = 0;
    for unit in units {
        if let Some(unit) = unit {
            count += 1;
            pending.push(alphabet.value(unit).unwrap(), &mut out);
        }
    }
    pending.finish(&mut out);
    assert_eq!(count, len + 1);
    assert_eq!(out.len(), len);
    for at in 0..len {
        assert_eq!(out[at], bytes[at]);
    }
}
