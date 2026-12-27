//! 文字の幅の関数の判断の性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::*;

fn shape() -> impl Strategy<Value = Shape> {
    prop_oneof![Just(Shape::Whole), Just(Shape::Sixteenth), Just(Shape::Sides), Just(Shape::FloatSides)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_appended_bytes_read_back_as_the_values(shape in shape(), values in proptest::array::uniform3(-40_000i32..40_000)) {
        let mut bytes = Vec::new();
        let appended = shape.append(values, &mut bytes);
        let [_, width, _] = values;
        let fits = |value: i32| i16::try_from(value).is_ok();
        let words: Vec<[u8; 4]> = bytes.as_chunks::<4>().0.to_vec();
        match shape {
            Shape::Whole => prop_assert_eq!(words, vec![width.to_le_bytes()]),
            Shape::Sides => prop_assert_eq!(words, values.map(i32::to_le_bytes).to_vec()),
            Shape::Sixteenth => {
                prop_assert_eq!(appended.is_ok(), fits(width));
                if appended.is_ok() {
                    let found: Vec<f64> = words.into_iter().map(|word| f64::from(f32::from_le_bytes(word)) * 16.0).collect();
                    prop_assert_eq!(found, vec![f64::from(width)]);
                }
            }
            Shape::FloatSides => {
                prop_assert_eq!(appended.is_ok(), values.iter().all(|&value| fits(value)));
                if appended.is_ok() {
                    let found: Vec<f64> = words.into_iter().map(|word| f64::from(f32::from_le_bytes(word))).collect();
                    prop_assert_eq!(found, values.map(f64::from).to_vec());
                }
            }
        }
        prop_assert_eq!(float_bytes(width).is_some(), fits(width));
        prop_assert_eq!(sixteenth_bytes(width).is_some(), fits(width));
    }

    #[test]
    fn a_range_is_taken_by_its_bytes(first in 0u32..0x2_0000, last in 0u32..0x2_0000, double in any::<bool>(), shape in shape()) {
        let codes = Codes { first, last };
        let in_bytes = first <= last && (first..=last).all(|code| code / 256 == first / 256 && code <= if double { 0xFFFF } else { 0xFF });
        prop_assert_eq!(codes.in_bytes(double), in_bytes);
        prop_assert_eq!(codes.in_units(shape), first <= last && (shape.has_sides() || last <= 0xFFFF));
        if first > last {
            prop_assert_eq!(codes.no_dc_error(Reading::Units, shape), WinError::INVALID_PARAMETER);
        }
        prop_assert_eq!(codes.no_dc_error(Reading::Bytes, Shape::Whole), WinError::INVALID_PARAMETER);
        prop_assert_eq!(numbered(codes).map(u32::from), first.checked_add(last).filter(|&sum| sum <= 0xFFFF));
    }

    #[test]
    fn small_values_split_the_advance(step in -100i32..100, left in -100i32..100, width in -100i32..100, right in -100i64..100, over in 0u32..4, code in any::<u32>(), count in 0u32..1000, shape in shape()) {
        let [before, inked, after] = Advance(step).split(Inked { left, width }).expect("小さい値");
        prop_assert_eq!(before.saturating_add(inked).saturating_add(after), step);
        let wide = right.saturating_sub(left.into()).saturating_add(over.into()).max(1);
        prop_assert_eq!(Columns { left: left.into(), right }.inked(over), Some(Inked { left, width: i32::try_from(wide).expect("小さい値") }));
        prop_assert_eq!(u32::from(unit_of(code)), code % 0x1_0000);
        prop_assert_eq!(glyph_list_bytes(count), Some(sake_num::host_len(count).saturating_mul(2)));
        prop_assert_eq!(shape.none_listed() == 1, shape == Shape::Whole);
    }
}
