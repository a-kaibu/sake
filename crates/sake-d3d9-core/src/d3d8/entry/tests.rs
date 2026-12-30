//! Direct3DCreate8 の性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn only_a_known_version_makes_a_factory(version in prop_oneof![Just(120u32), Just(220), Just(221), any::<u32>()], called in any::<bool>(), factory in any::<u32>()) {
        let mut created = called;
        let step = Direct3dCreate8::start(&mut created, (Revision(version),));
        prop_assert!(created);
        if accepts(version) {
            let Ok(Step::Ask(NewFactory, made)) = step else {
                return Err(TestCaseError::fail("作る頼みが要る"));
            };
            let done = Direct3dCreate8::resume(&mut created, made, factory);
            prop_assert_eq!(done, Ok(Step::Done(answer(!called, factory))));
        } else {
            prop_assert_eq!(step, Ok(Step::Done(answer(!called, 0))));
        }
    }
}
