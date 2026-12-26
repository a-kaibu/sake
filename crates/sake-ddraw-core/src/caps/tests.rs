use proptest::prelude::*;

use super::{WORDS, hardware, record, record_of, software};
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

    /// 古い版の記述は、新しい版の記述の先頭で、大きさの語だけが違う。
    #[test]
    fn a_shorter_record_is_the_head_of_the_longer_one(words in prop::collection::vec(any::<u32>(), WORDS), count in 1..=WORDS) {
        let (short, long) = (record_of(&words, count), record(&words));
        let bytes = count.saturating_mul(4);
        prop_assert_eq!(short.len(), bytes);
        prop_assert_eq!(short.first_chunk::<4>().map(|size| u32::from_le_bytes(*size)), u32::try_from(bytes).ok());
        prop_assert_eq!(short.get(4..), long.get(4..bytes));
    }

    /// 実行の記述の大きさの語はいつも空で (大きさは写すときに書く)、使えると言う描き方は、色の仕組みと旗を伴う。
    #[test]
    fn a_device_that_claims_models_has_flags(rasterizer in prop::sample::select(vec![Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Mmx, Rasterizer::Hal, Rasterizer::Tnl]), edition in prop::sample::select(vec![Edition::First { counts: 0 }, Edition::Second, Edition::Third])) {
        for words in [hardware(rasterizer), software(rasterizer, edition)] {
            prop_assert_eq!(words[0], 0);
            prop_assert!(words[2] == 0 || words[1] != 0 && words[3] != 0);
        }
        // 色の仕組みは、Ramp だけが一色 (1) で、他は三原色 (2)。
        let drawn = if rasterizer.draws_in_software() || rasterizer == Rasterizer::Ramp { software(rasterizer, edition) } else { hardware(rasterizer) };
        prop_assert_eq!(drawn[2], if rasterizer == Rasterizer::Ramp { 1 } else { 2 });
        prop_assert_eq!(hardware(rasterizer)[2] == 0, rasterizer.draws_in_software() || rasterizer == Rasterizer::Ramp);
    }
}
