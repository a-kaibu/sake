//! 表の引き方を、小さな表で動かす。

use proptest::prelude::*;

use super::*;

static CAPS: [Caps<4>; 1] = [Caps { kind: 1, answer: Answer::Ok, words: [7; 4] }];
static CHANGES: [(u32, Changes); 2] = [(0x40, &[(2, 5)]), (0x80, &[(9, 5)])];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_behavior_changes_only_its_words(kind in 0u32..3, behavior in prop_oneof![Just(0x40u32), Just(0x80), any::<u32>()]) {
        let found = caps_of(&CAPS, DeviceType(kind));
        prop_assert_eq!(found.is_some(), kind == 1);
        let made = changed([7; 4], &CHANGES, behavior);
        prop_assert_eq!(made, (behavior == 0x40).then_some([7, 7, 5, 7]));
    }

    #[test]
    fn a_column_is_found_by_its_key(key in 0u32..3, column in 0u32..4) {
        let rows = [(1u32, [10u32, 11])];
        let found = answer_at(&rows, &key, &[1u32, 2], &column);
        prop_assert_eq!(found, (key == 1 && (column == 1 || column == 2)).then(|| column.wrapping_add(9)));
    }
}

static COLUMNS: Columns<1, 1> = Columns { uses: &[(1, 3)], formats: &[((1, 22, 21), [Answer::Ok])], depth_formats: &[75], depths: &[((1, 22, 22), [Answer::NotAvailable])] };

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_columns_are_found_by_their_keys(usage in 0u32..3, depth in 74u32..77, format in 20u32..23) {
        let device = DeviceType(1);
        let wanted = Wanted { usage, resource: 3, format };
        prop_assert_eq!(COLUMNS.device_format(FormatQuery { device, display: 22, wanted }), (usage == 1 && format == 21).then_some(Answer::Ok));
        prop_assert_eq!(COLUMNS.depth_match(DepthQuery { device, display: 22, target: 22, depth }), (depth == 75).then_some(Answer::NotAvailable));
    }
}
