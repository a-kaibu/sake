use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Startup, append_wide, module_path, startup_record, wide_startup_record};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn module_paths_end_in_one_zero_and_keep_the_front(units in proptest::collection::vec(any::<u16>(), 0..24), size in 0u32..30) {
        let length = u32::try_from(units.len()).map_err(|_| TestCaseError::fail("長さ"))?;
        let fits = length < size;
        let kept = if fits { units.len() } else { units.len().min(usize::try_from(size.saturating_sub(1)).map_err(|_| TestCaseError::fail("大きさ"))?) };
        for (width, each) in [(Encoding::Ansi, 1), (Encoding::Wide, 2)] {
            let got = module_path(&units, width, size).ok_or_else(|| TestCaseError::fail("短いパス"))?;
            prop_assert_eq!(got.length, fits.then_some(length));
            let mut expected: Vec<u8> = units[..kept].iter().flat_map(|unit| unit.to_le_bytes().into_iter().take(each)).collect();
            expected.extend(std::iter::repeat_n(0, each));
            // バッファを超えて書かない (大きさ 0 のときは書かない)。
            prop_assert!(size == 0 || expected.chunks(each).count() <= usize::try_from(size).map_err(|_| TestCaseError::fail("大きさ"))?);
            prop_assert_eq!(got.bytes.as_slice(), expected.as_slice());
        }
    }

    #[test]
    fn wide_names_are_appended_after_what_was_there(before in proptest::collection::vec(any::<u8>(), 0..16), names in proptest::collection::vec(proptest::collection::vec(1u16.., 0..8), 0..4)) {
        let mut text = before.clone();
        let mut places = Vec::new();
        for name in &names {
            places.push(append_wide(&mut text, name.iter().copied()).ok_or_else(|| TestCaseError::fail("短い列"))?);
        }
        prop_assert_eq!(&text[..before.len()], &before[..]);
        // 返した位置から 0 の単位まで読むと、足した名前が返る。
        for (name, place) in names.iter().zip(places) {
            let rest = text.get(usize::try_from(place).map_err(|_| TestCaseError::fail("位置"))?..).ok_or_else(|| TestCaseError::fail("位置"))?;
            let read: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|unit| *unit != 0).collect();
            prop_assert_eq!(&read, name);
        }
        prop_assert_eq!(text.len(), names.iter().fold(before.len(), |length, name| length.saturating_add(name.len().saturating_mul(2)).saturating_add(2)));
    }

    #[test]
    fn startup_records_place_each_field(desktop: u32, title: u32, input: u32, output: u32, error: u32, flags: u32, show: u16) {
        let bytes = startup_record(Startup { desktop, title, input, output, error, flags, show });
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let expected = [(0, 68), (2, desktop), (3, title), (11, flags), (12, u32::from(show)), (14, input), (15, output), (16, error)];
        for (index, word) in words.iter().enumerate() {
            prop_assert_eq!(*word, expected.iter().find(|(at, _)| *at == index).map_or(0, |(_, value)| *value), "欄 {}", index);
        }
        let wide: Vec<u8> = wide_startup_record(Startup { desktop, title, input, output, error, flags, show }).into_iter().flat_map(u64::to_le_bytes).collect();
        let at = |offset: usize, size: usize| wide.get(offset..offset.saturating_add(size)).map(|field| field.iter().rev().fold(0, |value: u64, byte| (value << 8) | u64::from(*byte)));
        let handle = |value: u32| i64::from(value.cast_signed()).cast_unsigned();
        let fields = [(0, 4, 104), (16, 8, u64::from(desktop)), (24, 8, u64::from(title)), (60, 4, u64::from(flags)), (64, 2, u64::from(show)), (80, 8, handle(input)), (88, 8, handle(output)), (96, 8, handle(error))];
        for (offset, size, value) in fields {
            prop_assert_eq!(at(offset, size), Some(value), "番地 {}", offset);
        }
        prop_assert_eq!(wide.len(), 104);
    }
}
