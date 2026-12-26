use proptest::prelude::*;

use super::{WORDS, hardware, record, software};
use crate::devices::{Edition, Rasterizer};

#[test]
fn software_devices_have_no_hardware_abilities() {
    for rasterizer in [Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Mmx] {
        assert_eq!(hardware(rasterizer).iter().skip(4).copied().sum::<u32>(), 8 + 0x10 + 0x38 * 2);
    }
    assert_eq!(software(Rasterizer::Rgb, Edition::Second), software(Rasterizer::Mmx, Edition::First { counts: 1 }));
    assert_ne!(software(Rasterizer::Rgb, Edition::Second), software(Rasterizer::Rgb, Edition::Third));
}

#[test]
fn the_hal_hardware_abilities_are_the_measured_ones() {
    let words = hardware(Rasterizer::Hal);
    assert_eq!((words.get(1).copied(), words.get(3).copied()), (Some(0x1e3), Some(0x000b_bff1)));
    assert_eq!(hardware(Rasterizer::Tnl), words);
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
}
