use proptest::prelude::*;

use super::{Kind, kind_of, runs};

#[test]
fn kinds_come_from_the_table() {
    let points = [0x61, 0x20, 0x0A, 0xFE0F, 0x3042, 0xD800, 0x378, 0x1_F600];
    assert_eq!(points.map(kind_of), [Kind::Script(49), Kind::Common, Kind::Blank, Kind::Joiner, Kind::Script(37), Kind::Script(0), Kind::Script(0), Kind::Common]);
}

proptest! {
    #[test]
    fn runs_cover_the_text(units in prop::collection::vec(prop_oneof![0u16..0x100, 0x3000u16..0x3100, 0xD800u16..0xE000, 0xFE00u16..0xFE10, any::<u16>()], 0..24)) {
        let runs = runs(&units);
        let mut end = 0;
        for run in &runs {
            prop_assert_eq!(run.position, end);
            prop_assert!(run.length > 0);
            end = end.saturating_add(run.length);
        }
        prop_assert_eq!(usize::try_from(end).ok(), Some(units.len()));
        for pair in runs.windows(2) {
            let (left, right) = (pair.first().map(|run| (run.script, run.blank)), pair.get(1).map(|run| (run.script, run.blank)));
            prop_assert_ne!(left, right);
        }
    }
}
