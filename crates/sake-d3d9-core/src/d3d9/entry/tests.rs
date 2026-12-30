//! Direct3DCreate9 の性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn each_first_outcome_clears_the_error(versions in prop::collection::vec(prop_oneof![Just(31u32), Just(32), Just(220), any::<u32>()], 1..6), factory in any::<u32>()) {
        let (mut accepted, mut refused) = (false, false);
        let mut seen = [false; 2];
        for version in versions {
            let known = known_version(version);
            let had = seen.get_mut(usize::from(known)).expect("二つ");
            let first = !core::mem::replace(had, true);
            let wanted = |value| if first { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) };
            let step = Direct3dCreate9::start(Seen { accepted: &mut accepted, refused: &mut refused }, (Revision(version),));
            match step {
                Ok(Step::Ask(NewFactory, made)) => {
                    prop_assert!(known);
                    let done = Direct3dCreate9::resume(Seen { accepted: &mut accepted, refused: &mut refused }, made, factory);
                    let done = done.map(|step| match step {
                        Step::Done(answer) => Some(answer),
                        Step::Ask(..) => None,
                    });
                    prop_assert_eq!(done, Ok(Some(wanted(factory))));
                }
                Ok(Step::Done(answer)) => {
                    prop_assert!(!known);
                    prop_assert_eq!(answer, wanted(0));
                }
                Err(halt) => return Err(TestCaseError::fail(format!("{halt:?}"))),
            }
        }
    }
}
