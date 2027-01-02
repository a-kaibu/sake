use proptest::prelude::*;

use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::*;
use crate::encoder::asking::copied;

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

proptest! {
    /// 書いた値は種類の幅に縮めて読め、書いていない性質と違う種類の書き込みは値を変えない。
    #[test]
    fn a_written_value_is_read_back(value: u32, kind in 0_u16..30) {
        for container in [Container::Bmp, Container::Png, Container::Jpeg] {
            let mut bag = Bag::new(container);
            for property in bag.properties() {
                let name = wide(property.name);
                let unset = bag.read(&name);
                if kind != property.holds.kind() {
                    let refused = bag.expects(&name, kind);
                    prop_assert_eq!(refused, Err(Refusal::PropertyType));
                }
                let expected = bag.expects(&name, property.holds.kind());
                prop_assert_eq!(expected, Ok(property.holds));
                let after = bag.read(&name);
                prop_assert_eq!(after, unset);
                let written = match property.holds.element() {
                    Some(_) => Written::Array(Some(Array { lower: 0, bytes: value.to_le_bytes().to_vec() })),
                    None => Written::Value(value),
                };
                let stored = bag.write(&name, written.clone());
                prop_assert_eq!(stored, Ok(()));
                let mask = match property.holds {
                    Holds::Byte => 0xFF,
                    Holds::Flag => 0xFFFF,
                    Holds::Fraction | Holds::Words | Holds::Bytes => u32::MAX,
                };
                let kept = match written {
                    Written::Value(value) => Written::Value(value & mask),
                    array @ Written::Array(_) => array,
                };
                let read = bag.read(&name);
                prop_assert_eq!(read, Ok((property.holds.kind(), kept)));
            }
            let unknown = bag.read(&wide("imagequality"));
            prop_assert_eq!(unknown, Err(Refusal::Failed));
        }
    }

    /// 配列の性質は、下限 0 で長さの合う配列だけを Initialize で受ける。
    #[test]
    fn written_tables_are_checked_at_initialize(count in 0_usize..70, lower in -1_i32..2) {
        let mut bag = Bag::new(Container::Jpeg);
        let plain = bag.tables();
        prop_assert_eq!(plain, Ok(Custom::default()));
        let array = Array { lower, bytes: vec![1; count.saturating_mul(4)] };
        bag.write(&wide("Luminance"), Written::Array(Some(array))).ok();
        let taken = bag.tables().map(|tables| tables.luma.quant.is_some());
        let expected = if lower == 0 && count == 64 { Ok(true) } else { Err(Refusal::InvalidArgument) };
        prop_assert_eq!(taken, expected);
        prop_assert!(bag.holds_arrays());
        bag.write(&wide("Luminance"), Written::Array(None)).ok();
        prop_assert!(!bag.holds_arrays());
        let absent = bag.tables();
        prop_assert_eq!(absent, Err(Refusal::InvalidArgument));
    }

    /// 画質と間引きは書いた値に従い、範囲の外は断る。
    #[test]
    fn settings_follow_the_written_values(fraction in -0.5_f32..1.5, sampling in 0_u32..8) {
        let mut bag = Bag::new(Container::Jpeg);
        let plain = Some(bag.settings());
        prop_assert_eq!(plain, Some(Ok(Settings::default())));
        bag.write(&wide("ImageQuality"), Written::Value(fraction.to_bits())).ok();
        bag.write(&wide("JpegYCrCbSubsampling"), Written::Value(sampling)).ok();
        let settings = bag.settings();
        match Quality::from_fraction(fraction) {
            None => prop_assert_eq!(settings, Err(Refusal::ValueOutOfRange)),
            Some(_) if sampling > 4 => prop_assert_eq!(settings, Err(Refusal::InvalidArgument)),
            Some(quality) => prop_assert_eq!(settings.map(|settings| settings.quality), Ok(quality)),
        }
    }
}

proptest! {
    /// 配列を写した答えだけが、最後のエラーを 0 にする。
    #[test]
    fn a_copied_array_clears_the_last_error(value: u32, arrays: bool) {
        let answer = copied(Ok(Answer::new(value)), arrays).map(|answer| (answer.value, answer.error)).ok();
        prop_assert_eq!(answer, Some((value, arrays.then_some(WinError::SUCCESS))));
    }
}
