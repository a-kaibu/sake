//! 桁を分けて丸める所の性質。Windows 実機との照合は guest/vardec.c の縦断試験。

use super::{Digits, Rest};

/// 任意の三桁の数字と -4 から 2 までの冪で、切り捨てた値と残りは、整数の割り算の商と余りに合い、丸めは真ん中なら偶数へ。
#[kani::proof]
#[kani::unwind(6)]
fn oleaut_digits_split() {
    let units: [u8; 3] = kani::any();
    kani::assume(units[0] <= 9 && units[1] <= 9 && units[2] <= 9 && units[2] != 0 && units[0] != 0);
    let exponent: i32 = kani::any();
    kani::assume((-4..=2).contains(&exponent));
    let digits = Digits { negative: false, digits: units.to_vec(), exponent };
    let number = u32::from(units[0]) * 100 + u32::from(units[1]) * 10 + u32::from(units[2]);
    let (by, times) = match exponent {
        -4 => (10_000, 1),
        -3 => (1000, 1),
        -2 => (100, 1),
        -1 => (10, 1),
        0 => (1, 1),
        1 => (1, 10),
        _ => (1, 100),
    };
    let (whole, rest) = digits.split(0).unwrap();
    let whole = u32::try_from(whole).unwrap();
    assert!(whole * by <= number * times && number * times < (whole + 1) * by);
    let twice = 2 * (number * times - whole * by);
    assert_eq!(rest, if twice < by { Rest::Below } else if twice == by { Rest::Half } else { Rest::Above });
    let rounded = u32::try_from(digits.rounded(crate::digits::Keep { places: 0, most: 38 }).unwrap()).unwrap();
    assert_eq!(rounded, whole + u32::from(twice > by || (twice == by && whole % 2 == 1)));
}
