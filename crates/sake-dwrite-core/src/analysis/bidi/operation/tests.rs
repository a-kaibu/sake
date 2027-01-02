use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::step::{Answer, Operation, Step};

use super::{AnalyzeBidi, E_INVALIDARG, Levels, S_OK, grouped};
use crate::analysis::tests::{Only, owners};
use crate::analysis::{Answered, Wanted};

proptest! {
    #[test]
    fn runs_cover_the_levels(picks in prop::collection::vec((0u8..2, 0u8..3), 0..24)) {
        let levels: Vec<Levels> = picks.into_iter().map(|(explicit, resolved)| Levels { explicit, resolved }).collect();
        let runs = grouped(&levels);
        let spread: Vec<Levels> = runs.iter().flat_map(|run| core::iter::repeat_n(run.levels, usize::try_from(run.length).unwrap())).collect();
        prop_assert_eq!(spread, levels);
        for pair in runs.windows(2) {
            prop_assert_ne!(pair.first().map(|run| run.levels), pair.get(1).map(|run| run.levels));
        }
    }

    #[test]
    fn the_direction_is_checked(direction in 0u32..8, length in 0u32..3) {
        let (mut table, mut memory) = (Only, BTreeMap::new());
        let args = (ComObject(1), ComObject(2), Index(0), DataLength(length), ComObject(3));
        let Ok(Step::Ask(Wanted::Direction { .. }, next)) = AnalyzeBidi::start(owners(&mut table, &mut memory), args) else {
            return Err(TestCaseError::fail("向きを尋ねない"));
        };
        let step = AnalyzeBidi::resume(owners(&mut table, &mut memory), next, Answered { result: direction, contents: Vec::new() });
        match step {
            Ok(Step::Done(answer)) => {
                let expected = if direction > 3 { E_INVALIDARG } else { S_OK };
                prop_assert!(answer == Answer::new(expected) && (direction > 3 || length == 0));
            }
            Ok(Step::Ask(wanted, _)) => {
                let asks_text = matches!(wanted, Wanted::Text { .. });
                prop_assert!(asks_text && direction <= 3 && length > 0);
            }
            Err(halt) => return Err(TestCaseError::fail(format!("{halt:?}"))),
        }
    }
}
