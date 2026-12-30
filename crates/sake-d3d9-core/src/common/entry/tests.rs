//! IDirect3D を作る頼みの性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_factory_is_made_only_for_a_known_version(first in any::<bool>(), known in any::<bool>(), factory in any::<u32>()) {
        let wanted = |value| if first { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) };
        match open(Made { first }, known) {
            Step::Ask(NewFactory, made) => {
                prop_assert!(known);
                prop_assert_eq!(opened(made, factory), Step::Done(wanted(factory)));
            }
            Step::Done(done) => {
                prop_assert!(!known);
                prop_assert_eq!(done, wanted(0));
            }
        }
    }
}
