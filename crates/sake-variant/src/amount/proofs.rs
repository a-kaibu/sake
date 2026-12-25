//! 整数の幅と、浮動小数点の数の丸めの性質。Windows 実機との照合は guest/varnumber.c と guest/vardec.c の縦断試験。

use super::{Whole, rounded};

/// 任意の整数の種類。
fn whole() -> Whole {
    match kani::any::<u8>() {
        0 => Whole::Tiny,
        1 => Whole::Byte,
        2 => Whole::Short,
        3 => Whole::Word,
        4 => Whole::Long,
        5 => Whole::Dword,
        6 => Whole::Huge,
        7 => Whole::Wide,
        8 => Whole::Int,
        _ => Whole::Uint,
    }
}

/// どの種類のどのビットでも、値にして切れば幅の中の元のビットに戻る。範囲の中の値だけが入り、入ったビットは元の値に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_variant_number() {
    let kind = whole();
    let bits: u64 = kani::any();
    let inside = u64::MAX >> (64 - kind.width());
    assert_eq!(kind.cut(kind.value(bits)), bits & inside);
    let value: i128 = kani::any();
    let (least, most) = if kind.signed() {
        (-1i128 << (kind.width() - 1), (1i128 << (kind.width() - 1)) - 1)
    } else {
        (0, i128::from(inside))
    };
    match kind.fit(value) {
        Ok(bits) => {
            assert!(least <= value && value <= most);
            assert!(bits <= inside);
            assert_eq!(kind.value(bits), value);
        }
        Err(_) => assert!(value < least || value > most),
    }
}

/// 任意の 16 ビットの整数の半分の丸めは、元との差が半分以下で、ちょうど真ん中なら偶数。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_real_rounds() {
    let double: i16 = kani::any();
    let found = rounded(f64::from(double) * 0.5, 1).unwrap();
    let rest = i128::from(double) - 2 * found;
    assert!((-1..=1).contains(&rest));
    assert!(rest == 0 || found % 2 == 0);
    assert_eq!(rounded(f64::NAN, 1), None);
    assert_eq!(rounded(f64::INFINITY, 1), None);
}
