//! 十進の丸めと、DECIMAL の欄の性質。Windows 実機との照合は guest/vardec.c の縦断試験。

use super::{Decimal, LIMIT, PLACES, nearest};

/// 任意の 16 ビットの値を 10・100・1000・10000 で割った答えは、差が半分以下で、ちょうど半分なら偶数。0 で割れば 0。
#[kani::proof]
#[kani::unwind(5)]
fn oleaut_nearest() {
    let value: u16 = kani::any();
    for by in [10i64, 100, 1000, 10_000] {
        let found = nearest(u128::from(value), super::By(by.unsigned_abs().into()));
        assert!(found <= 0xFFFF);
        let twice = 2 * (i64::from(value) - i64::try_from(found).unwrap() * by);
        assert!(twice.abs() <= by);
        assert!(twice.abs() != by || found.is_multiple_of(2));
    }
    assert_eq!(nearest(u128::from(value), super::By(0)), 0);
}

/// 96 ビットに入る全ての値は、四語にして読めば元に戻り、種類の語も保つ。四語はどの値でも、桁の数と符号が正しいときだけ読める。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_decimal_words() {
    let (negative, scale, value, kind): (bool, u32, u128, u16) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(scale <= PLACES);
    let made = Decimal::of(negative, scale, value);
    assert_eq!(made.is_some(), value < LIMIT);
    if let Some(decimal) = made {
        let words = decimal.words(kind);
        assert_eq!(words[0] & 0xFFFF, u32::from(kind));
        assert_eq!(Decimal::read(super::Words(words)), Some(decimal));
    }
    let words: [u32; 4] = kani::any();
    let [_, _, places, sign] = words[0].to_le_bytes();
    assert_eq!(Decimal::read(super::Words(words)).is_some(), places <= 28 && (sign == 0 || sign == 0x80));
    let compared = Decimal::compared(super::Words(words));
    assert_eq!(compared.is_some(), places <= 28);
    assert!(compared.is_none_or(|decimal| decimal.negative == (sign >= 0x80)));
    assert!(Decimal::read(super::Words(words)).is_none_or(|decimal| compared == Some(decimal)));
}
