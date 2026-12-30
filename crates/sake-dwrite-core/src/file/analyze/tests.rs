use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::faces::calls::tests::{OUT, glyphs, held, memory, read};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_file_tells_its_kind_and_faces(at in any::<prop::sample::Index>(), this in 0_u32..7) {
        let table = held(at);
        let mut memory = memory();
        let [supported, kind, face, faces] = [OUT, OUT + 4, OUT + 8, OUT + 12].map(Va::new);
        let step = Analyze::start(glyphs(&table, &[], &mut memory), (ComObject(this), supported, kind, face, faces));
        prop_assert_eq!(step.is_ok(), this == 2);
        let Ok(Step::Ask(asked, told)) = step else { return Ok(()) };
        prop_assert_eq!(asked, Needed::Works(Work::Table));
        let done = Analyze::resume(glyphs(&table, &[], &mut memory), told, None);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        let row = table.0.row;
        let words = [1, file_kind(row.kind), row.kind, row.faces];
        prop_assert_eq!(read(&memory, OUT, 16), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>());
    }
}
