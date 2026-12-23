//! 192 ビットの計算と、十進の丸めと桁の数の性質。Windows 実機との照合は guest/vardecs.c の縦断試験。

use super::{LIMIT, Wide, fit, reach, stripped};
use crate::win::oleaut32::variant::change::Refused;

/// 192 ビットの整数の下の 128 ビット。
fn low(value: Wide) -> u128 {
    let [_, _, a, b, c, d] = value.0;
    u128::from(a) << 96 | u128::from(b) << 64 | u128::from(c) << 32 | u128::from(d)
}

/// 任意の 192 ビットの整数。
fn any() -> Wide {
    Wide(kani::any())
}

/// 128 ビットの値はそのまま入り、96 ビットに入るときだけ値に戻る。10 を掛けて一桁を足した値を 10 で割れば、元の値と桁に戻る。
#[kani::proof]
#[kani::unwind(25)]
fn oleaut_wide_steps() {
    let value: u128 = kani::any();
    let wide = Wide::of(value);
    assert_eq!(low(wide), value);
    assert_eq!(wide.small(), (value < LIMIT).then_some(value));
    let (number, digit): (u16, u32) = (kani::any(), kani::any());
    kani::assume(digit < 10);
    let longer = Wide::of(u128::from(number)).times(10, digit);
    assert_eq!(low(longer), u128::from(number) * 10 + u128::from(digit));
    assert_eq!(longer.tenth(), (Wide::of(u128::from(number)), digit));
}

/// 任意の 192 ビットの和は、下の 128 ビットが普通の和と同じで、差で元に戻る。
#[kani::proof]
#[kani::unwind(25)]
fn oleaut_wide_sums() {
    let (first, second) = (any(), any());
    let sum = first.plus(second);
    assert_eq!(low(sum), low(first).wrapping_add(low(second)));
    assert_eq!(sum.minus(second), first);
}

/// 小数点の下が 29 桁の任意の 16 ビットの値は、28 桁へ一度だけ、真ん中なら偶数へ丸める。0 桁で 96 ビットを超えれば断る。
#[kani::proof]
#[kani::unwind(7)]
fn oleaut_decimal_fits() {
    let (negative, value): (bool, u16) = (kani::any(), kani::any());
    let value = u128::from(value);
    let made = fit(negative, 29, Wide::of(value)).unwrap();
    assert_eq!((made.negative, made.scale), (negative, 28));
    let twice = 2 * made.value * 10;
    assert!(twice.abs_diff(2 * value) <= 10);
    assert!(twice.abs_diff(2 * value) != 10 || made.value % 2 == 0);
    assert_eq!(fit(negative, 0, Wide::of(LIMIT)), Err(Refused::Overflow));
    assert_eq!(fit(negative, 0, Wide::of(LIMIT - 1)).map(|made| made.value), Ok(LIMIT - 1));
}

/// 任意の 16 ビットの値の 4 桁までの終わりの 0 は、値を変えずに全て除く。
#[kani::proof]
#[kani::unwind(6)]
fn oleaut_decimal_strips() {
    let (value, scale): (u16, u32) = (kani::any(), kani::any());
    kani::assume(scale <= 4);
    let (left, places) = stripped(u128::from(value), scale);
    assert!(places <= scale);
    assert_eq!(left * 10u128.pow(scale - places), u128::from(value));
    assert!(places == 0 || left % 10 != 0);
}

/// 任意の 96 ビットの商に増やす桁は、9 桁までで、小数点の下が 28 桁を超えず、桁を増やした値は 96 ビットに入る。
#[kani::proof]
#[kani::unwind(11)]
#[kani::solver(kissat)]
fn oleaut_quotient_reach() {
    /// 10 の冪ごとの、上の 64 ビットの上限 (この値は入らない)。
    const ABOVE: [u128; 10] = {
        let mut out = [0; 10];
        let mut at = 0;
        while at < 10 {
            out[at] = (LIMIT - 1) / 10u128.pow(at as u32) >> 32;
            at += 1;
        }
        out
    };
    let (value, scale): (u128, i32) = (kani::any(), kani::any());
    kani::assume(value < LIMIT && scale <= 28 && scale >= -28);
    let more = reach(value, scale);
    assert!(more <= 9 && (more == 0 || scale + more.cast_signed() <= 28));
    assert!(more == 0 || value >> 32 < ABOVE[more as usize]);
    // 一つ多い桁は、入らないか、桁の数が多すぎる。
    assert!(more == 9 || scale + more.cast_signed() + 1 > 28 || value >> 32 >= ABOVE[more as usize + 1]);
}
