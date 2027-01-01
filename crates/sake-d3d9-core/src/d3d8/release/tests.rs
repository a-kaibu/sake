//! Release を、装置一つの表で動かす。

use proptest::prelude::*;

use super::*;
use crate::common::lives::{Refused, Remains};
use crate::common::table::Object;
use crate::d3d8::fixed::tests::DEVICE;
use crate::d3d8::switch::ScreenCall;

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
        let restored = Full { window, style: 1, ex_style: 2, home: [640, 480], presented, refresh: 64 };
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
            let Ok(Step::Ask(Leaving::Restore { call: ScreenCall::Uncover { window: at, style: 1, ex_style: 2 }, clear }, after)) = next else {
                return Err(TestCaseError::fail("窓の様式を戻す呼び出しが要る"));
            };
            prop_assert_eq!((at, clear), (window, presented));
            let next = Release::<Plain>::resume(Releasable { objects: &mut objects, full: &mut full }, after, ());
            let Ok(Step::Ask(Leaving::Restore { call: ScreenCall::Mode { width: 640, height: 480 }, clear: false }, after)) = next else {
                return Err(TestCaseError::fail("画面の大きさを戻す呼び出しが要る"));
            };
            let done = Release::<Plain>::resume(Releasable { objects: &mut objects, full: &mut full }, after, ());
            let answered = matches!(done, Ok(Step::Done(answer)) if answer.value == 0);
            prop_assert!(answered);
        }
        let gone = Release::<Plain>::start(Releasable { objects: &mut objects, full: &mut full }, (DEVICE,));
        prop_assert!(matches!(gone, Err(Halt::Refused(_))));
    }
}
