use core::cmp::Ordering;

use proptest::prelude::*;

use super::Numeral::{self, Double, Float, Signed, Unsigned};

#[test]
fn strings_are_as_recorded() {
    let texts: Vec<Option<String>> = [Float(0.1), Double(0.1), Double(1e21), Double(1e-7), Float(1.0 / 3.0), Double(1.0 / 3.0), Double(-0.0), Double(f64::INFINITY), Double(f64::NAN), Unsigned(u64::MAX), Signed(-1)].map(Numeral::text).into();
    let recorded = ["0.1", "0.1", "1e+21", "1e-07", "0.3333333", "0.3333333333333333", "-0", "inf", "nan", "18446744073709551615", "-1"];
    assert_eq!(texts, recorded.map(|text| Some(text.to_owned())));
}

#[test]
fn whole_reals_wrap_and_the_rest_is_cut() {
    let values = [-0.5, -2.5, -1e10, -1e19, -1e21, 1.9e19, 1e30, 123_456.789, -0.0, f64::INFINITY, f64::NAN];
    let unsigned = [1 << 63, 1 << 63, 18_446_744_063_709_551_616, 8_446_744_073_709_551_616, 14_570_924_054_025_338_880, 553_255_926_290_448_384, 5_076_964_154_930_102_272, 123_456, 0, u64::MAX, 1 << 63];
    assert_eq!(values.map(|value| Double(value).unsigned()), unsigned.map(Some));
    let signed = [0, -2, -10_000_000_000, i64::MIN, i64::MIN, i64::MIN, i64::MIN, 123_456, 0, i64::MIN, i64::MIN];
    assert_eq!(values.map(|value| Double(value).signed()), signed);
    assert_eq!(Float(1e21).unsigned(), Some(3_875_840_060_561_555_456));
    assert_eq!([Double(-0.0), Double(f64::NAN), Float(0.1), Signed(0), Unsigned(0)].map(Numeral::truth), [false, true, true, false, false]);
}

#[test]
fn integers_become_the_nearest_reals() {
    assert_eq!(Signed(-9_000_000_000).float(), Some(-9e9));
    assert_eq!(Unsigned(u64::MAX).double(), Some(18_446_744_073_709_551_616.0));
    assert_eq!(Double(0.1).float(), Some(0.1_f32));
    assert_eq!(Float(0.1).double(), Some(f64::from(0.1_f32)));
    // 1 と次の `float` の中央は偶数へ、中央を僅かに超えれば上へ
    let middle = 1.0 + f64::from(f32::EPSILON) / 2.0;
    assert_eq!([middle, middle + f64::EPSILON].map(|value| Double(value).float()), [Some(1.0), Some(1.0 + f32::EPSILON)]);
}

#[test]
fn numbers_are_ordered_as_recorded() {
    assert_eq!(Signed(1).order(Double(1.0)), Some(Ordering::Equal));
    assert_eq!(Signed(1).order(Double(1.5)), Some(Ordering::Less));
    assert_eq!(Signed(-1).order(Unsigned(u64::MAX)), Some(Ordering::Less));
    assert_eq!(Float(0.1).order(Double(0.1)), Some(Ordering::Greater));
    assert_eq!(Signed(9_007_199_254_740_993).order(Double(9_007_199_254_740_992.0)), Some(Ordering::Equal));
    assert_eq!(Double(f64::NAN).order(Double(f64::NAN)), None);
}

proptest! {
    #[test]
    fn equal_numbers_hash_alike(value: i32) {
        let numbers = [Signed(i64::from(value)), Double(f64::from(value))];
        prop_assert_eq!(numbers.map(Numeral::hash_value), [numbers[0].hash_value(); 2]);
        prop_assert_eq!(Double(-0.0).hash_value(), Signed(0).hash_value());
    }

    #[test]
    fn integers_read_back(value: i64) {
        let number = Signed(value);
        prop_assert_eq!(number.signed(), value);
        prop_assert_eq!(number.unsigned(), Some(value.cast_unsigned()));
        prop_assert_eq!(number.order(number), Some(Ordering::Equal));
        prop_assert_eq!(number.text(), Some(value.to_string()));
        prop_assert_eq!(number.truth(), value != 0);
    }

    #[test]
    fn reals_agree_with_integers(value: i32, other: f64) {
        let real = Double(f64::from(value));
        prop_assert_eq!(real.signed(), i64::from(value));
        prop_assert_eq!(real.unsigned(), Some(i64::from(value).cast_unsigned()));
        prop_assert_eq!(real.order(Signed(i64::from(value))), Some(Ordering::Equal));
        let number = Double(other);
        prop_assert_eq!(number.double().map(f64::to_bits), Some(other.to_bits()));
        prop_assert!(number.float().is_some());
        prop_assert_eq!(number.order(number).is_none(), other.is_nan());
    }
}
