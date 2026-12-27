//! Release を、装置一つの表で動かす。

use proptest::prelude::*;

use super::*;
use crate::common::lives::{Refused, Remains};
use crate::common::table::Object;
use crate::d3d8::fixed::tests::DEVICE;

/// 数えるだけの物。
struct Plain;

impl Counting<Vec<u8>> for Plain {
    fn part_of(&self) -> Option<u32> {
        None
    }

    fn remains(self, this: u32, _: &mut Table<Self>) -> Result<Remains<Va>, Refused> {
        let _ = this;
        Ok(Remains::nothing())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_last_release_of_a_full_screen_device_restores_it(refs in 1u32..5, window in any::<u32>(), presented in any::<bool>()) {
        let mut objects: Table<Plain> = core::iter::once((DEVICE.0, Object::new(refs, None, Plain))).collect();
        let restored = Full { window, style: 1, ex_style: 2, home: [640, 480], presented };
        let mut full: BTreeMap<u32, Full> = core::iter::once((DEVICE.0, restored)).collect();
        for left in (0..refs).rev() {
            let step = Release::<Plain>::start(Releasable { objects: &mut objects, full: &mut full }, (DEVICE,));
            if left > 0 {
                let counted = matches!(step, Ok(Step::Done(answer)) if answer.value == left);
                prop_assert!(counted);
                continue;
            }
            let Ok(Step::Ask(Leaving::Reclaim(_), after)) = step else {
                return Err(TestCaseError::fail("消えた装置の区画を返す頼みが要る"));
            };
            let next = Release::<Plain>::resume(Releasable { objects: &mut objects, full: &mut full }, after, ());
            let asked = matches!(next, Ok(Step::Ask(Leaving::Restore { full, refs: 0 }, _)) if full == restored);
            prop_assert!(asked);
        }
        let gone = Release::<Plain>::start(Releasable { objects: &mut objects, full: &mut full }, (DEVICE,));
        prop_assert!(matches!(gone, Err(Halt::Refused(_))));
    }
}
