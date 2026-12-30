//! 小さな表を引く。

use proptest::prelude::*;

use super::*;
use crate::common::queries::DepthQuery;

static CAPS_TABLE: [Caps; 2] = [Caps { kind: 1, answer: Answer::Ok, words: [7; CAPS] }, Caps { kind: 2, answer: Answer::InvalidDevice, words: [0; CAPS] }];

/// 一行ずつの小さな表。
pub(crate) static TABLES: Tables = Tables {
    identifiers: &[Identifier { flags: 0, texts: ["a", "b", "c"], words: [9; 10] }],
    modes: &[(22, &[[640, 480, 60, 22], [800, 600, 70, 22]])],
    display_mode: [1024, 768, 64, 22],
    display_formats: &[22, 23],
    adapter_caps: &CAPS_TABLE,
    types: &[((1, 22), [[Answer::Ok, Answer::NotAvailable]; 8])],
    columns: Columns { uses: &[(0, 3), (1, 1)], formats: &[((1, 22, 21), [Answer::Ok; 18])], depth_formats: &[80, 75], depths: &[((1, 22, 22), [Answer::NotAvailable; 10])] },
    samples: &[((1, 21, true), [(Answer::Ok, 3); 17])],
    conversions: &[(21, Answer::NotAvailable)],
    device_caps: &[(0x40, &[(3, 5)])],
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn modes_are_listed_by_format(format in 21u32..24, index in 0u32..4) {
        prop_assert_eq!(TABLES.modes_of(format).is_some(), format == 22);
        prop_assert_eq!(TABLES.mode_count(format), (format == 22).then_some(2));
        let mode = TABLES.mode(D3dFormat(format), Index(index));
        prop_assert_eq!(mode.map(|[width, ..]| *width), (format == 22 && index < 2).then_some(if index == 0 { 640 } else { 800 }));
    }

    #[test]
    fn a_behavior_changes_only_the_hal_words(behavior in prop_oneof![Just(0x40u32), any::<u32>()], kind in 0u32..4) {
        prop_assert_eq!(TABLES.adapter_caps(DeviceType(kind)).is_some(), kind == 1 || kind == 2);
        let made = TABLES.device_caps(behavior);
        prop_assert_eq!(made.is_some(), behavior == 0x40);
        if let Some(made) = made {
            for (at, word) in made.iter().enumerate() {
                prop_assert_eq!(*word, if at == 3 { 5 } else { 7 });
            }
        }
    }

    #[test]
    fn answers_are_looked_up_by_their_columns(windowed in any::<bool>(), count in 0u32..24, flags in 0u32..3) {
        prop_assert_eq!(TABLES.identifier(flags).is_some(), flags == 0);
        let answer = if windowed { Answer::NotAvailable } else { Answer::Ok };
        prop_assert_eq!(TABLES.device_type(TypeQuery { device: HAL, display: 22, back: 23, windowed }), Some(answer));
        prop_assert_eq!(TABLES.device_type(TypeQuery { device: HAL, display: 22, back: 24, windowed }), None);
        let wanted = Wanted { usage: 1, resource: 1, format: 21 };
        prop_assert_eq!(TABLES.columns.device_format(FormatQuery { device: HAL, display: 22, wanted }), Some(Answer::Ok));
        prop_assert_eq!(TABLES.creatable(Wanted { usage: 0, resource: 3, format: 21 }), Some(true));
        prop_assert_eq!(TABLES.creatable(Wanted { usage: 2, resource: 3, format: 21 }), None);
        prop_assert_eq!(TABLES.columns.depth_match(DepthQuery { device: HAL, display: 22, target: 22, depth: 75 }), Some(Answer::NotAvailable));
        let sampled = TABLES.samples(SampleQuery { device: HAL, format: 21, windowed, count });
        prop_assert_eq!(sampled, (windowed && count < 17).then_some((Answer::Ok, 3)));
    }

    #[test]
    fn only_the_hal_conversions_are_known(kind in 0u32..3, source in 20u32..23, target in 21u32..24) {
        let known = kind == 1 && source == 21 && target == 22;
        prop_assert_eq!(TABLES.conversion(ConversionQuery { device: DeviceType(kind), source, target }), known.then_some(Answer::NotAvailable));
    }
}
