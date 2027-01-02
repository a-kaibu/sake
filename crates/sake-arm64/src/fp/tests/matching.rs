//! 任意の値で、実 CPU の答えか定義と比べる。

use sake_isa::{QuietNan, Sign};
use super::*;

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
        let fixed = |size, sign| Fixed { size, sign, fraction: 0 };
        prop_assert_eq!(to_fixed(wide, x, fixed(Size::X, Sign::Signed), Rounding::Zero, &mut now), signed);
        prop_assert_eq!(to_fixed(wide, x, fixed(Size::X, Sign::Unsigned), Rounding::Zero, &mut now), unsigned);
        prop_assert_eq!(to_fixed(wide, x, fixed(Size::W, Sign::Signed), Rounding::Zero, &mut now), word);
        let text = format!("{whole}");
        let from: f64 = format!("{}", whole.cast_signed()).parse().unwrap();
        let (from_unsigned, low): (f64, f32) = (text.parse().unwrap(), text.parse().unwrap());
        let made = from_fixed(wide, whole, fixed(Size::X, Sign::Signed), &mut now);
        prop_assert!(same_double(made, from));
        let made = from_fixed(wide, whole, fixed(Size::X, Sign::Unsigned), &mut now);
        prop_assert!(same_double(made, from_unsigned));
        let made = from_fixed(narrow, whole, fixed(Size::X, Sign::Unsigned), &mut now);
        prop_assert!(same_single(made, low));
        // 小数部のビットは、2 の冪で割るのと同じ。
        let halves = Fixed { size: Size::X, sign: Sign::Unsigned, fraction: 1 };
        let made = from_fixed(wide, whole, halves, &mut now);
        prop_assert!(same_double(made, from_unsigned / 2.0));
    }

    #[test]
    fn comparisons_match_the_host(a in single(), b in single(), x in double(), y in double()) {
        let mut now = NEAREST;
        let (h1, h2) = (f32::from_bits(a), f32::from_bits(b));
        prop_assert_eq!(compare(Precision::Single, Operands { a: u64::from(a), b: u64::from(b) }, QuietNan::Passes, &mut now), h1.partial_cmp(&h2));
        prop_assert_eq!(compare(Precision::Single, Operands { a: u64::from(a), b: u64::from(a) }, QuietNan::Passes, &mut now), (!h1.is_nan()).then_some(Ordering::Equal));
        let (d1, d2) = (f64::from_bits(x), f64::from_bits(y));
        prop_assert_eq!(compare(Precision::Double, Operands { a: x, b: y }, QuietNan::Passes, &mut now), d1.partial_cmp(&d2));
        let mut now = NEAREST;
        prop_assert_eq!(compare(Precision::Double, Operands { a: x, b: y }, QuietNan::Raises, &mut now).is_none(), now.status == Status::INVALID);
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
