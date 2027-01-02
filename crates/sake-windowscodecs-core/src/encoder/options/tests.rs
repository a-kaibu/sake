use proptest::prelude::*;

use super::*;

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
                if matches!(property.holds, Holds::Words | Holds::Bytes) {
                    prop_assert!(bag.write(&name, property.holds.kind(), value).is_err());
                    continue;
                }
                if kind != property.holds.kind() {
                    let refused = bag.write(&name, kind, value).ok();
                    prop_assert_eq!(refused, Some(Err(Refusal::PropertyType)));
                    let after = bag.read(&name);
                    prop_assert_eq!(after, unset);
                }
                let written = bag.write(&name, property.holds.kind(), value).ok();
                prop_assert_eq!(written, Some(Ok(())));
                let mask = match property.holds {
                    Holds::Byte => 0xFF,
                    Holds::Flag => 0xFFFF,
                    Holds::Fraction | Holds::Words | Holds::Bytes => u32::MAX,
                };
                let read = bag.read(&name);
                prop_assert_eq!(read, Ok((property.holds.kind(), value & mask)));
            }
            let unknown = bag.read(&wide("imagequality"));
            prop_assert_eq!(unknown, Err(Refusal::Failed));
        }
    }

    /// 画質と間引きは書いた値に従い、範囲の外は断る。
    #[test]
    fn settings_follow_the_written_values(fraction in -0.5_f32..1.5, sampling in 0_u32..8) {
        let mut bag = Bag::new(Container::Jpeg);
        let plain = bag.settings().ok();
        prop_assert_eq!(plain, Some(Ok(Settings::default())));
        bag.write(&wide("ImageQuality"), 4, fraction.to_bits()).ok();
        bag.write(&wide("JpegYCrCbSubsampling"), 17, sampling).ok();
        let settings = bag.settings().ok().ok_or_else(|| TestCaseError::fail("halted"))?;
        match Quality::from_fraction(fraction) {
            None => prop_assert_eq!(settings, Err(Refusal::ValueOutOfRange)),
            Some(_) if sampling > 4 => prop_assert_eq!(settings, Err(Refusal::InvalidArgument)),
            Some(quality) => prop_assert_eq!(settings.map(|settings| settings.quality), Ok(quality)),
        }
    }
}
