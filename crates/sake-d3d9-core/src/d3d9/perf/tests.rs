//! 計測の印の性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_the_first_end_searches_for_the_tool(sought in any::<bool>()) {
        let mut tool = sought;
        let answers = [
            begin_event(Marking { sought: &mut tool }, (Color(0), Va::new(0))),
            get_status(Marking { sought: &mut tool }, ()),
            query_repeat_frame(Marking { sought: &mut tool }, ()),
            set_mark(Marking { sought: &mut tool }, (Color(0), Va::new(0))),
            set_options(Marking { sought: &mut tool }, (Flags(0),)),
        ];
        let wanted = [NO_LEVEL, 0, 0, 0, 0];
        for (answer, value) in answers.into_iter().zip(wanted) {
            prop_assert_eq!(answer, if sought { Ok(Answer::new(value)) } else { Err(refused(D3d9Case::FirstMarker)) });
        }
        prop_assert_eq!(debug_set_mute(Marking { sought: &mut tool }, ()), Ok(Answer::new(0)));
        prop_assert_eq!(tool, sought);
        let first = end_event(Marking { sought: &mut tool }, ());
        prop_assert_eq!(first, Ok(if sought { Answer::new(NO_LEVEL) } else { Answer::fail(WinError::MOD_NOT_FOUND, NO_LEVEL) }));
        prop_assert_eq!(end_event(Marking { sought: &mut tool }, ()), Ok(Answer::new(NO_LEVEL)));
        prop_assert!(tool);
    }
}
