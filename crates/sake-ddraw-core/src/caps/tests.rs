use proptest::prelude::*;

use super::{WORDS, hardware, record, software};
use crate::devices::{Edition, Rasterizer};

#[test]
fn software_devices_have_no_hardware_abilities() {
    for rasterizer in [Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Mmx] {
        assert_eq!(hardware(rasterizer, &[]).iter().skip(4).copied().sum::<u32>(), 8 + 0x10 + 0x38 * 2);
    }
    assert_eq!(software(Rasterizer::Rgb, Edition::Second), software(Rasterizer::Mmx, Edition::First { counts: 1 }));
    assert_ne!(software(Rasterizer::Rgb, Edition::Second), software(Rasterizer::Rgb, Edition::Third));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 記述は大きさの語 252 と、先頭を除いた語の並び。
    #[test]
    fn a_record_copies_all_words_but_the_first(words in prop::collection::vec(any::<u32>(), WORDS)) {
        let bytes = record(&words);
        let read: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        prop_assert_eq!(read.len(), WORDS);
        prop_assert_eq!(read.first().copied(), Some(252));
        prop_assert_eq!(read.get(1..), words.get(1..));
    }

    #[test]
    fn hal_words_come_from_the_seventh_record(hal in prop::collection::vec(any::<u8>(), 236)) {
        let words = hardware(Rasterizer::Hal, &hal);
        prop_assert_eq!(words.len(), WORDS);
        prop_assert_eq!(words.get(1).copied(), Some(0x1e3));
        prop_assert_eq!(words.get(3).copied(), hal.as_chunks::<4>().0.first().map(|word| u32::from_le_bytes(*word)));
    }
}
