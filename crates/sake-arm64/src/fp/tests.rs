extern crate std;

use sake_isa::Operands;
use core::cmp::Ordering;
use std::format;
use std::vec::Vec;

use super::*;
use crate::Size;
use proptest::prelude::*;

const ALL: [Precision; 3] = [Precision::Half, Precision::Single, Precision::Double];
const NEAREST: Env = Env { control: Control::START, status: Status::CLEAR };

/// 端の値に近いものを多く含む、単精度のビット。
fn single() -> impl Strategy<Value = u32> {
    prop_oneof![
        any::<u32>(),
        (any::<bool>(), 0u32..=0xFF, prop_oneof![0u32..4, 0x7F_FFFCu32..=0x7F_FFFF])
            .prop_map(|(sign, exponent, fraction)| u32::from(sign) << 31 | exponent << 23 | fraction),
        (any::<bool>(), 0x7Eu32..0x82, 0u32..0x80_0000).prop_map(|(sign, exponent, fraction)| u32::from(sign) << 31 | exponent << 23 | fraction),
    ]
}

/// 端の値に近いものを多く含む、倍精度のビット。
fn double() -> impl Strategy<Value = u64> {
    const ONES: u64 = 0xF_FFFF_FFFF_FFFF;
    prop_oneof![
        any::<u64>(),
        (any::<bool>(), 0u64..=0x7FF, prop_oneof![0u64..4, ONES - 3..=ONES])
            .prop_map(|(sign, exponent, fraction)| u64::from(sign) << 63 | exponent << 52 | fraction),
        (any::<bool>(), 0x3FEu64..0x402, 0..=ONES).prop_map(|(sign, exponent, fraction)| u64::from(sign) << 63 | exponent << 52 | fraction),
    ]
}

/// 単精度の結果が、機械の計算と等しい (NaN のビットは仕様の別の決まりに従う)。
fn same_single(found: u64, host: f32) -> bool {
    let found = f32::from_bits(u32::try_from(found).unwrap());
    if host.is_nan() { found.is_nan() } else { found.to_bits() == host.to_bits() }
}

fn same_double(found: u64, host: f64) -> bool {
    if host.is_nan() { f64::from_bits(found).is_nan() } else { found == host.to_bits() }
}

fn env(control: Control) -> Env {
    Env { control, status: Status::CLEAR }
}

#[test]
fn the_formats_match_the_host() {
    assert_eq!((Precision::Single.fraction(), Precision::Double.fraction()), (f32::MANTISSA_DIGITS - 1, f64::MANTISSA_DIGITS - 1));
    assert_eq!((Precision::Single.bias(), Precision::Double.bias()), (f32::MAX_EXP - 1, f64::MAX_EXP - 1));
    assert_eq!((Precision::Single.sign(), Precision::Double.sign()), (u64::from((-0.0f32).to_bits()), (-0.0f64).to_bits()));
    assert_eq!((Precision::Single.quiet(), Precision::Double.quiet()), (1 << 22, 1 << 51));
    for precision in ALL {
        assert_eq!(precision.top(), u64::try_from(precision.bias() * 2 + 1).unwrap());
        assert_eq!(precision.bits(), precision.fraction() + precision.top().count_ones() + 1);
    }
    // IEEE 754 の binary16。
    assert_eq!((Precision::Half.bits(), Precision::Half.fraction(), Precision::Half.bias()), (16, 10, 15));
    assert_eq!((Precision::Half.sign(), Precision::Half.quiet()), (0x8000, 0x200));
}

#[test]
fn special_values_follow_the_rules_of_arm() {
    let single = Precision::Single;
    let bits = |value: f32| u64::from(value.to_bits());
    assert_eq!((single.zero(true), single.zero(false)), (bits(-0.0), 0));
    assert_eq!((single.infinity(true), single.infinity(false)), (bits(f32::NEG_INFINITY), bits(f32::INFINITY)));
    assert_eq!(ALL.map(Precision::default_nan), [0x7E00, 0x7FC0_0000, 0x7FF8_0000_0000_0000]);
    let (quiet, signaling) = (0xFFC0_1234, 0x7F80_0056);
    let kind = |value| unpack(single, value, &mut NEAREST.clone());
    assert!(kind(quiet).is_nan() && kind(signaling).is_nan() && !kind(bits(f32::INFINITY)).is_nan());
    assert!(kind(bits(f32::NEG_INFINITY)).is_infinite() && !kind(quiet).is_infinite());
    assert!(kind(bits(-0.0)).is_zero() && !kind(1).is_zero());
    // 信号を出す NaN は、後ろにあっても先に選ばれ、静かになる。
    let mut now = NEAREST;
    assert_eq!(add(single, Operands { a: quiet, b: signaling }, false, &mut now), 0x7FC0_0056);
    assert_eq!(now.status, Status::INVALID);
    // 静かな NaN どうしなら最初のもので、例外は無い。
    let mut now = NEAREST;
    assert_eq!(add(single, Operands { a: quiet, b: 0x7FC0_0001 }, false, &mut now), quiet);
    assert_eq!(now.status, Status::CLEAR);
    let mut now = env(Control { default_nan: true, ..Control::START });
    assert_eq!(multiply(single, Operands { a: bits(1.0), b: quiet }, &mut now), 0x7FC0_0000);
    // 無効な演算。
    let infinity = bits(f32::INFINITY);
    for run in [
        |now: &mut Env| add(Precision::Single, Operands { a: 0x7F80_0000, b: 0xFF80_0000 }, false, now),
        |now: &mut Env| multiply(Precision::Single, Operands { a: 0x7F80_0000, b: 0 }, now),
        |now: &mut Env| divide(Precision::Single, Operands { a: 0, b: 0 }, now),
        |now: &mut Env| divide(Precision::Single, Operands { a: 0x7F80_0000, b: 0x7F80_0000 }, now),
        |now: &mut Env| root(Precision::Single, 0xBF80_0000, now),
    ] {
        let mut now = NEAREST;
        assert_eq!((run(&mut now), now.status), (0x7FC0_0000, Status::INVALID));
    }
    // FMULX の 0 と無限大の積は 2。
    let mut now = NEAREST;
    assert_eq!(multiply_extended(single, Operands { a: infinity, b: bits(-0.0) }, &mut now), bits(-2.0));
    assert_eq!(multiply_extended(single, Operands { a: bits(3.0), b: bits(0.5) }, &mut now), bits(1.5));
    assert_eq!(now.status, Status::CLEAR);
    // FZ は、読んだ非正規化数を 0 にして IDC を、小さすぎる答えを 0 にして UFC を積む。
    let flush = Control { flush: true, ..Control::START };
    let mut now = env(flush);
    assert_eq!((add(single, Operands { a: 1, b: bits(1.0) }, false, &mut now), now.status), (bits(1.0), Status::DENORMAL));
    let mut now = env(flush);
    assert_eq!((multiply(single, Operands { a: 0x0080_0000, b: bits(-0.5) }, &mut now), now.status), (bits(-0.0), Status::UNDERFLOW));
    // 半精度は、二つ目の形式なら、無限大も NaN も無い。
    let mut now = env(Control { alternative_half: true, ..Control::START });
    assert_eq!((convert(single, Precision::Half, infinity, Rounding::Nearest, &mut now), now.status), (0x7FFF, Status::INVALID));
    assert_eq!(convert(Precision::Half, single, 0x7FFF, Rounding::Nearest, &mut now), bits(131_008.0));
}

#[test]
fn the_control_register_keeps_only_its_fields() {
    assert_eq!(Control::from_register(0), Control::START);
    assert_eq!(Control::from_register(u64::MAX).register(), 0x07C0_0000);
    for (value, rounding) in [(0, Rounding::Nearest), (1, Rounding::Up), (2, Rounding::Down), (3, Rounding::Zero)] {
        let control = Control::from_register(value << 22);
        assert_eq!(control, Control { rounding, ..Control::START });
        assert_eq!(control.register(), value << 22);
    }
    assert_eq!(Control::from_register(1 << 24), Control { flush: true, ..Control::START });
    assert_eq!(Control::from_register(1 << 25), Control { default_nan: true, ..Control::START });
    assert_eq!(Control::from_register(1 << 26), Control { alternative_half: true, ..Control::START });
}

#[test]
fn the_status_register_keeps_only_its_fields() {
    assert_eq!(Status::from_register(u64::MAX).register(), 0x0800_009F);
    let mut status = Status::CLEAR;
    status.raise(Status::INVALID);
    status.raise(Status::SATURATED);
    assert_eq!(status.register(), 1 << 27 | 1);
}

#[test]
fn integers_round_in_every_direction() {
    // 4 倍した値 → 丸めた整数。
    let round = |quarters: u128, rounding, negative| drop_bits(quarters, 2, rounding, negative).0;
    for (rounding, negative, expected) in [
        (Rounding::Nearest, false, [2, 2, 2, 3, 3, 3, 4]),
        (Rounding::Away, false, [2, 2, 3, 3, 3, 3, 4]),
        (Rounding::Up, false, [2, 3, 3, 3, 3, 4, 4]),
        (Rounding::Up, true, [2, 2, 2, 2, 3, 3, 3]),
        (Rounding::Down, false, [2, 2, 2, 2, 3, 3, 3]),
        (Rounding::Down, true, [2, 3, 3, 3, 3, 4, 4]),
        (Rounding::Zero, true, [2, 2, 2, 2, 3, 3, 3]),
        (Rounding::Odd, false, [2, 3, 3, 3, 3, 3, 3]),
    ] {
        // 2、2.25、2.5、2.75、3、3.25、3.5 (最も近い偶数へは 2、2、2、3、3、3、4)。
        let found: Vec<u128> = (8..15).map(|quarters| round(quarters, rounding, negative)).collect();
        assert_eq!(found, expected, "{rounding:?} {negative}");
    }
    assert_eq!(drop_bits(5, 0, Rounding::Up, false), (5, false));
    // 全てのビットを落とす。
    assert_eq!(drop_bits(1 << 127, 128, Rounding::Nearest, false), (0, true));
    assert_eq!(drop_bits((1 << 127) + 1, 128, Rounding::Nearest, false), (1, true));
    assert_eq!(drop_bits(u128::MAX, 200, Rounding::Away, false), (0, true));
    // 整数への丸めは、頼まれたときだけ不正確を積む。
    let bits = 2.5f64.to_bits();
    let mut now = NEAREST;
    assert_eq!(round_to_integral(Precision::Double, bits, Rounding::Nearest, false, &mut now), 2.0f64.to_bits());
    assert_eq!(now.status, Status::CLEAR);
    assert_eq!(round_to_integral(Precision::Double, bits, Rounding::Away, true, &mut now), 3.0f64.to_bits());
    assert_eq!(now.status, Status::INEXACT);
}

#[test]
fn overflow_follows_the_direction() {
    let (most, infinity) = (u64::from(f32::MAX.to_bits()), u64::from(f32::INFINITY.to_bits()));
    let sign = Precision::Single.sign();
    for (rounding, positive, negative) in [
        (Rounding::Nearest, infinity, infinity),
        (Rounding::Up, infinity, most),
        (Rounding::Down, most, infinity),
        (Rounding::Zero, most, most),
        (Rounding::Odd, most, most),
    ] {
        for (sign, expected) in [(0, positive), (sign, negative)] {
            let mut now = env(Control { rounding, ..Control::START });
            assert_eq!(add(Precision::Single, Operands { a: most | sign, b: most | sign }, false, &mut now), expected | sign, "{rounding:?}");
            assert_eq!(now.status.register(), Status::OVERFLOW.register() | Status::INEXACT.register());
        }
    }
}

proptest! {
    #[test]
    fn arithmetic_matches_the_host(a in single(), b in single(), c in single(), x in double(), y in double(), z in double()) {
        let mut now = NEAREST;
        {
            let p = Precision::Single;
            let [p1, p2, p3] = [a, b, c].map(u64::from);
            let [h1, h2, h3] = [a, b, c].map(f32::from_bits);
            let pair = Operands { a: p1, b: p2 };
            let made = add(p, pair, false, &mut now);
            prop_assert!(same_single(made, h1 + h2));
            let made = add(p, pair, true, &mut now);
            prop_assert!(same_single(made, h1 - h2));
            let made = multiply(p, pair, &mut now);
            prop_assert!(same_single(made, h1 * h2));
            let made = divide(p, pair, &mut now);
            prop_assert!(same_single(made, h1 / h2));
            let made = root(p, p1, &mut now);
            prop_assert!(same_single(made, h1.sqrt()));
            let made = multiply_add(p, p3, pair, &mut now);
            prop_assert!(same_single(made, h1.mul_add(h2, h3)));
        }
        let p = Precision::Double;
        let [h1, h2, h3] = [x, y, z].map(f64::from_bits);
        let pair = Operands { a: x, b: y };
        let made = add(p, pair, false, &mut now);
        prop_assert!(same_double(made, h1 + h2));
        let made = add(p, pair, true, &mut now);
        prop_assert!(same_double(made, h1 - h2));
        let made = multiply(p, pair, &mut now);
        prop_assert!(same_double(made, h1 * h2));
        let made = divide(p, pair, &mut now);
        prop_assert!(same_double(made, h1 / h2));
        let made = root(p, x, &mut now);
        prop_assert!(same_double(made, h1.sqrt()));
        let made = multiply_add(p, z, pair, &mut now);
        prop_assert!(same_double(made, h1.mul_add(h2, h3)));
    }

    #[test]
    fn conversions_match_the_host(a in single(), x in double(), whole in any::<u64>()) {
        let mut now = NEAREST;
        let (narrow, wide) = (Precision::Single, Precision::Double);
        let (h, d) = (f32::from_bits(a), f64::from_bits(x));
        let made = convert(narrow, wide, u64::from(a), Rounding::Nearest, &mut now);
        prop_assert!(same_double(made, f64::from(h)));
        // 正確な十進の文字列を読ませて、一度だけ丸めた値を得る。
        let host: f32 = if d.is_finite() { format!("{d:.1074}").parse().unwrap() } else { format!("{d}").parse().unwrap() };
        let made = convert(wide, narrow, x, Rounding::Nearest, &mut now);
        prop_assert!(same_single(made, host));
        for (rounding, host) in [
            (Rounding::Nearest, d.round_ties_even()),
            (Rounding::Away, d.round()),
            (Rounding::Up, d.ceil()),
            (Rounding::Down, d.floor()),
            (Rounding::Zero, d.trunc()),
        ] {
            let made = round_to_integral(wide, x, rounding, false, &mut now);
            prop_assert!(same_double(made, host));
        }
        // 範囲の外は端の値、NaN は 0。
        let near = match d {
            _ if d.is_nan() => 0,
            _ if d.abs() < 1e30 => format!("{:.0}", d.trunc()).parse::<i128>().unwrap(),
            _ if d < 0.0 => i128::MIN,
            _ => i128::MAX,
        };
        let signed = i64::try_from(near.clamp(i64::MIN.into(), i64::MAX.into())).unwrap().cast_unsigned();
        let unsigned = u64::try_from(near.clamp(0, u64::MAX.into())).unwrap();
        let word = u64::from(i32::try_from(near.clamp(i32::MIN.into(), i32::MAX.into())).unwrap().cast_unsigned());
        let fixed = |size, signed| Fixed { size, signed, fraction: 0 };
        prop_assert_eq!(to_fixed(wide, x, fixed(Size::X, true), Rounding::Zero, &mut now), signed);
        prop_assert_eq!(to_fixed(wide, x, fixed(Size::X, false), Rounding::Zero, &mut now), unsigned);
        prop_assert_eq!(to_fixed(wide, x, fixed(Size::W, true), Rounding::Zero, &mut now), word);
        let text = format!("{whole}");
        let from_signed: f64 = format!("{}", whole.cast_signed()).parse().unwrap();
        let (from_unsigned, low): (f64, f32) = (text.parse().unwrap(), text.parse().unwrap());
        let made = from_fixed(wide, whole, fixed(Size::X, true), &mut now);
        prop_assert!(same_double(made, from_signed));
        let made = from_fixed(wide, whole, fixed(Size::X, false), &mut now);
        prop_assert!(same_double(made, from_unsigned));
        let made = from_fixed(narrow, whole, fixed(Size::X, false), &mut now);
        prop_assert!(same_single(made, low));
        // 小数部のビットは、2 の冪で割るのと同じ。
        let halves = Fixed { size: Size::X, signed: false, fraction: 1 };
        let made = from_fixed(wide, whole, halves, &mut now);
        prop_assert!(same_double(made, from_unsigned / 2.0));
    }

    #[test]
    fn comparisons_match_the_host(a in single(), b in single(), x in double(), y in double()) {
        let mut now = NEAREST;
        let (h1, h2) = (f32::from_bits(a), f32::from_bits(b));
        prop_assert_eq!(compare(Precision::Single, Operands { a: u64::from(a), b: u64::from(b) }, false, &mut now), h1.partial_cmp(&h2));
        prop_assert_eq!(compare(Precision::Single, Operands { a: u64::from(a), b: u64::from(a) }, false, &mut now), (!h1.is_nan()).then_some(Ordering::Equal));
        let (d1, d2) = (f64::from_bits(x), f64::from_bits(y));
        prop_assert_eq!(compare(Precision::Double, Operands { a: x, b: y }, false, &mut now), d1.partial_cmp(&d2));
        let mut now = NEAREST;
        prop_assert_eq!(compare(Precision::Double, Operands { a: x, b: y }, true, &mut now).is_none(), now.status == Status::INVALID);
        if d1.is_nan() || d2.is_nan() {
            return Ok(());
        }
        // 正の 0 は負の 0 より大きい。
        let larger = if d1 > d2 || (d1 == d2 && !d1.is_sign_negative()) { x } else { y };
        for number in [false, true] {
            prop_assert_eq!(extreme(Precision::Double, Extreme { largest: true, number }, Operands { a: x, b: y }, &mut now), larger);
            let smaller = extreme(Precision::Double, Extreme { largest: false, number }, Operands { a: x, b: y }, &mut now);
            prop_assert_eq!(smaller, if larger == x { y } else { x });
        }
    }

    #[test]
    fn steps_and_estimates_follow_their_definitions(a in single(), b in single(), word in any::<u32>()) {
        let p = Precision::Single;
        let mut now = NEAREST;
        let (x, y) = (f32::from_bits(a), f32::from_bits(b));
        if x.is_finite() && y.is_finite() {
            // 積と和を一度だけ丸める。
            let step = step_reciprocal(p, Operands { a: u64::from(a), b: u64::from(b) }, &mut now);
            prop_assert!(same_single(step, (-x).mul_add(y, 2.0)));
            let halved = f64::from(-x).mul_add(f64::from(y), 3.0) / 2.0;
            let step = f64::from(f32::from_bits(u32::try_from(step_root(p, Operands { a: u64::from(a), b: u64::from(b) }, &mut now)).unwrap()));
            prop_assert!(step.is_infinite() || (step - halved).abs() <= halved.abs() * 1.3e-7 + f64::from(f32::from_bits(1)));
        }
        // 見積もりの誤差は 2^-8 より小さい。
        let near = |found: u64, exact: f64| {
            let found = f64::from(f32::from_bits(u32::try_from(found).unwrap()));
            (found / exact - 1.0).abs() < 1.0 / 256.0
        };
        if x.is_normal() && (1.0 / x).is_normal() {
            prop_assert!(near(estimate_reciprocal(p, u64::from(a), &mut now), 1.0 / f64::from(x)));
            let root = u64::from(a & 0x7FFF_FFFF);
            prop_assert!(near(estimate_root(p, root, &mut now), 1.0 / f64::from(x.abs()).sqrt()));
            let flipped = f32::from_bits(u32::try_from(exponent_reciprocal(p, u64::from(a), &mut now)).unwrap());
            prop_assert_eq!(flipped.to_bits(), (a ^ 0x7F80_0000) & 0xFF80_0000);
        }
        // 整数は、最上位の上に小数点がある数の逆数で、答えの小数点は最上位の下。
        let value = f64::from(word) / 4_294_967_296.0;
        let read = |found: u64| f64::from(u32::try_from(found).unwrap()) / 2_147_483_648.0;
        let (reciprocal, root) = (read(integer_reciprocal(u64::from(word))), read(integer_root(u64::from(word))));
        let close = if value < 0.5 { reciprocal > 1.999 } else { (reciprocal * value - 1.0).abs() < 1.0 / 256.0 };
        prop_assert!(close, "{} の逆数が {}", value, reciprocal);
        let close = if value < 0.25 { root > 1.999 } else { (root * value.sqrt() - 1.0).abs() < 1.0 / 256.0 };
        prop_assert!(close, "{} の平方根の逆数が {}", value, root);
    }
}

#[test]
fn estimates_of_special_values_raise_their_exceptions() {
    let p = Precision::Single;
    let bits = |value: f32| u64::from(value.to_bits());
    let run = |op: fn(Precision, u64, &mut Env) -> u64, value| {
        let mut now = NEAREST;
        (op(p, value, &mut now), now.status)
    };
    assert_eq!(run(estimate_reciprocal, bits(-0.0)), (bits(f32::NEG_INFINITY), Status::DIVIDE));
    assert_eq!(run(estimate_reciprocal, bits(f32::INFINITY)), (0, Status::CLEAR));
    assert_eq!(run(estimate_reciprocal, 1).0, bits(f32::INFINITY));
    assert_eq!(run(estimate_root, bits(-0.0)), (bits(f32::NEG_INFINITY), Status::DIVIDE));
    assert_eq!(run(estimate_root, bits(-1.0)), (0x7FC0_0000, Status::INVALID));
    assert_eq!(run(estimate_root, bits(f32::INFINITY)), (0, Status::CLEAR));
    assert_eq!(run(exponent_reciprocal, 0), (0x7F00_0000, Status::CLEAR));
    // 無限大と 0 は、2 と 1.5 が答え。
    let mut now = NEAREST;
    assert_eq!(step_reciprocal(p, Operands { a: bits(f32::INFINITY), b: 0 }, &mut now), bits(2.0));
    assert_eq!(step_root(p, Operands { a: bits(f32::INFINITY), b: 0 }, &mut now), bits(1.5));
}

proptest! {
    /// 制御と状態のレジスタは、決まったビットだけを保つ。状態は起きたものを足していく。
    #[test]
    fn registers_keep_their_own_bits(value: u64, other: u64) {
        prop_assert_eq!(Control::from_register(value).register(), value & 0x07C0_0000);
        let mut status = Status::from_register(value);
        prop_assert_eq!(status.register(), value & 0x0800_009F);
        status.raise(Status::from_register(other));
        prop_assert_eq!(status.register(), (value | other) & 0x0800_009F);
    }
}
