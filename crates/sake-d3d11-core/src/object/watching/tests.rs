//! 知らせの登録と窓との関係の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::super::testing::{OUT, THIS, memory, table, words};
use super::*;
use crate::object::testing::watching;

fn a_factory() -> Objects<Kind> {
    table(Kind::Factory { first: true, watches: Watches::default() })
}

/// `event` を登録して、番号を返す (登録できなければ `None`)。
fn register(objects: &mut Objects<Kind>, event: u32) -> Option<u32> {
    let mut bytes = memory(0);
    let args = (ComObject(THIS), Handle(event), Va::new(OUT));
    let Ok(Step::Ask(Notice::Named(_), next)) = RegisterStereoEvent::start(watching(objects, &mut bytes), args) else { return None };
    let Ok(Step::Ask(Notice::Raise(_), _)) = RegisterStereoEvent::resume(watching(objects, &mut bytes), next, EVENT) else { return None };
    words(&bytes).first().copied()
}

proptest! {
    #[test]
    fn a_target_registers_once(event in 1u32..100) {
        let mut objects = a_factory();
        prop_assert_eq!(register(&mut objects, event), Some(1));
        prop_assert_eq!(register(&mut objects, event), None);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Hwnd(event), Param(0x400), Va::new(OUT));
        let Ok(Step::Ask(Notice::Window(_), next)) = RegisterOcclusionWindow::start(watching(&mut objects, &mut bytes), args) else { return Err(TestCaseError::fail("窓を尋ねない")) };
        let gone = RegisterOcclusionWindow::resume(watching(&mut objects, &mut bytes), next, 0);
        prop_assert_eq!(gone, Ok(Step::Done(Answer::fail(WinError::INVALID_WINDOW_HANDLE, INVALID_CALL))));
    }

    #[test]
    fn a_cookie_is_free_again_after_unregistering(event in 1u32..100) {
        let mut objects = a_factory();
        prop_assert_eq!(register(&mut objects, event), Some(1));
        let mut bytes = memory(0);
        prop_assert!(unregister_stereo(watching(&mut objects, &mut bytes), (ComObject(THIS), Param(1))).is_ok());
        prop_assert!(unregister_occlusion(watching(&mut objects, &mut bytes), (ComObject(THIS), Param(9))).is_ok());
        prop_assert_eq!(register(&mut objects, event), Some(1));
    }

    #[test]
    fn only_the_three_flags_associate(flags in 0u32..32) {
        let mut objects = a_factory();
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Hwnd(1), Flags(flags));
        let Ok(Step::Ask(_, next)) = MakeWindowAssociation::start(watching(&mut objects, &mut bytes), args) else { return Err(TestCaseError::fail("窓を尋ねない")) };
        let step = MakeWindowAssociation::resume(watching(&mut objects, &mut bytes), next, 1);
        prop_assert_eq!(step, Ok(Step::Done(Answer::new(if flags < 8 { 0 } else { INVALID_CALL }))));
    }
}

proptest! {
    #[test]
    fn only_an_event_is_set(found in 0u32..3) {
        let mut objects = table(crate::object::testing::a_device());
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Handle(5));
        let Ok(Step::Ask(Notice::Named(5), next)) = EnqueueSetEvent::start(watching(&mut objects, &mut bytes), args) else { return Err(TestCaseError::fail("ハンドルを尋ねない")) };
        let step = EnqueueSetEvent::resume(watching(&mut objects, &mut bytes), next, found);
        prop_assert_eq!(step.is_err(), found == OTHER);
        prop_assert_eq!(matches!(step, Ok(Step::Ask(Notice::Raise(5), _))), found == EVENT);
    }
}

proptest! {
    #[test]
    fn an_adapter_keeps_its_own_events(event in 1u32..100) {
        let mut objects = table(Kind::Adapter { index: 0, watches: Watches::default() });
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Handle(event), Va::new(OUT));
        let Ok(Step::Ask(Notice::Named(_), next)) = RegisterBudgetEvent::start(watching(&mut objects, &mut bytes), args) else { return Err(TestCaseError::fail("ハンドルを尋ねない")) };
        let told = RegisterBudgetEvent::resume(watching(&mut objects, &mut bytes), next, EVENT);
        prop_assert!(matches!(told, Ok(Step::Ask(Notice::Raise(raised), _)) if raised == event));
        let Ok(Step::Ask(Notice::Named(_), next)) = RegisterProtectionEvent::start(watching(&mut objects, &mut bytes), args) else { return Err(TestCaseError::fail("ハンドルを尋ねない")) };
        let quiet = RegisterProtectionEvent::resume(watching(&mut objects, &mut bytes), next, EVENT);
        prop_assert_eq!(quiet, Ok(Step::Done(Answer::new(0))));
        let closed = RegisterProtectionEvent::resume(watching(&mut objects, &mut bytes), next, NOTHING);
        prop_assert_eq!(closed, Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0x8007_000E))));
        prop_assert!(unregister_budget(watching(&mut objects, &mut bytes), (ComObject(THIS), Param(1))).is_ok());
        prop_assert!(unregister_protection(watching(&mut objects, &mut bytes), (ComObject(THIS), Param(1))).is_ok());
        prop_assert!(unregister_stereo(watching(&mut objects, &mut bytes), (ComObject(THIS), Param(1))).is_err());
    }
}
