use proptest::prelude::*;

use super::*;
use crate::common::queries::DepthQuery;

static CAPS_TABLE: [Caps; 2] = [Caps { kind: 1, answer: Answer::Ok, words: [7; CAPS] }, Caps { kind: 2, answer: Answer::InvalidDevice, words: [0; CAPS] }];

/// 一行ずつの小さな表。
pub(crate) static TABLES: Tables = Tables {
    identifiers: &[Identifier { flags: 0, texts: ["a", "b"], words: [9; 10] }],
    modes: &[[640, 480, 60], [800, 600, 70]],
    display_mode: [1024, 768, 64, 22],
    display_formats: &[22, 23],
    adapter_caps: &CAPS_TABLE,
    types: &[((1, 22), [[Answer::Ok, Answer::NotAvailable]; 7])],
    columns: Columns { uses: &[(0, 3), (1, 1)], formats: &[((1, 22, 21), [Answer::Ok; 84])], depth_formats: &[80, 75], depths: &[((1, 22, 22), [Answer::NotAvailable; 7])] },
    samples: &[((1, 21, 1), [Answer::Ok; 18])],
    device_caps: &[(0x40, &[(3, 5)])],
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_modes_come_twice(index in 0u32..6) {
        prop_assert_eq!(TABLES.mode_count(), 4);
        prop_assert_eq!(TABLES.mode_sizes().collect::<Vec<_>>(), [(640, 480), (800, 600)]);
        let mode = TABLES.mode(index);
        prop_assert_eq!(mode.is_some(), index < 4);
        if let Some([width, _, _, format]) = mode {
            prop_assert_eq!((width, format), (if index % 2 == 0 { 640 } else { 800 }, if index < 2 { 22 } else { 23 }));
        }
    }

    #[test]
    fn a_behavior_changes_only_its_words(kind in 0u32..4, behavior in prop_oneof![Just(0x40u32), any::<u32>()]) {
        let made = TABLES.device_caps(DeviceType(kind), behavior);
        prop_assert_eq!(made.is_some(), behavior == 0x40 && (kind == 1 || kind == 2));
        if let Some(made) = made {
            let base = TABLES.adapter_caps(DeviceType(kind)).expect("測った種類").words;
            for (at, (after, before)) in made.iter().zip(base).enumerate() {
                prop_assert_eq!(*after, if at == 3 { 5 } else { before });
            }
        }
    }

    #[test]
    fn answers_are_looked_up_by_their_columns(windowed in any::<bool>(), count in 0u32..24, flags in 0u32..3) {
        let hal = DeviceType(1);
        prop_assert_eq!(TABLES.identifier(flags).is_some(), flags == 0);
        let answer = if windowed { Answer::NotAvailable } else { Answer::Ok };
        prop_assert_eq!(TABLES.device_type(TypeQuery { device: hal, display: 22, back: 23, windowed }), Some(answer));
        prop_assert_eq!(TABLES.device_type(TypeQuery { device: hal, display: 22, back: 24, windowed }), None);
        let wanted = Wanted { usage: 1, resource: 1, format: 21 };
        prop_assert_eq!(TABLES.columns.device_format(FormatQuery { device: hal, display: 22, wanted }), Some(Answer::Ok));
        prop_assert_eq!(TABLES.creatable(Wanted { usage: 0, resource: 3, format: 21 }), Some(true));
        prop_assert_eq!(TABLES.creatable(Wanted { usage: 2, resource: 3, format: 21 }), None);
        prop_assert_eq!(TABLES.columns.depth_match(DepthQuery { device: hal, display: 22, target: 22, depth: 75 }), Some(Answer::NotAvailable));
        prop_assert_eq!(TABLES.samples(SampleQuery { device: hal, format: 21, windowed: true, count }).is_some(), count < 18);
    }
}
