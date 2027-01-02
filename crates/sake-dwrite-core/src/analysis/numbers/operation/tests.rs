use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::step::{Answer, Operation, Step};

use super::{AnalyzeNumberSubstitution, OVERFLOW};
use crate::analysis::tests::{Only, owners};
use crate::analysis::{Answered, Wanted};

const ARGS: (ComObject, ComObject, Index, DataLength, ComObject) = (ComObject(1), ComObject(2), Index(0), DataLength(4), ComObject(3));

proptest! {
    #[test]
    fn any_direction_reads_the_text(direction: u32) {
        let (mut table, mut memory) = (Only, BTreeMap::new());
        let Ok(Step::Ask(Wanted::Direction { .. }, numbering)) = AnalyzeNumberSubstitution::start(owners(&mut table, &mut memory), ARGS) else { return Err(TestCaseError::fail("向きを尋ねない")) };
        let step = AnalyzeNumberSubstitution::resume(owners(&mut table, &mut memory), numbering, Answered { result: direction, contents: Vec::new() });
        let text = matches!(step, Ok(Step::Ask(Wanted::Text { .. }, _)));
        prop_assert!(text);
    }

    #[test]
    fn the_length_must_not_overflow(first in 1_u32..4) {
        let (mut table, mut memory) = (Only, (0x1000..0x1008_u32).map(|at| (at, 0)).collect::<BTreeMap<u32, u8>>());
        let word = |value: u32| value.to_le_bytes().to_vec();
        let Ok(Step::Ask(_, numbering)) = AnalyzeNumberSubstitution::start(owners(&mut table, &mut memory), ARGS) else { return Err(TestCaseError::fail("向き")) };
        let Ok(Step::Ask(_, numbering)) = AnalyzeNumberSubstitution::resume(owners(&mut table, &mut memory), numbering, Answered { result: 0, contents: Vec::new() }) else { return Err(TestCaseError::fail("文章")) };
        let text = Answered { result: 0, contents: vec![word(0x1000), word(4)] };
        let Ok(Step::Ask(Wanted::Numbers { .. }, numbering)) = AnalyzeNumberSubstitution::resume(owners(&mut table, &mut memory), numbering, text) else { return Err(TestCaseError::fail("置き換え")) };
        let chunk = Answered { result: 0, contents: vec![word(first), word(0)] };
        let Ok(Step::Ask(Wanted::Numbers { position, .. }, numbering)) = AnalyzeNumberSubstitution::resume(owners(&mut table, &mut memory), numbering, chunk) else { return Err(TestCaseError::fail("次")) };
        prop_assert_eq!(position, first);
        let last = Answered { result: 0, contents: vec![word(u32::MAX), word(0)] };
        let step = AnalyzeNumberSubstitution::resume(owners(&mut table, &mut memory), numbering, last);
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(OVERFLOW)));
    }
}
