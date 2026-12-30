//! SetICMMode の証明。

use sake_winapi::error::WinError;

use super::{IcmError, IcmStep, Managed, icm_step};
use crate::colorspace::Transform;

/// SetICMMode: 任意の状態と形と DC の様子で、次の状態は形か元の状態か OFF で、答えと最後のエラーは測ったとおり。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_icm_step() {
    let current: u32 = kani::any();
    kani::assume(current == 1 || current == 2 || current == 4);
    let managed = match kani::any::<u8>() {
        0 => Managed::Section,
        1 => Managed::Before,
        2 => Managed::First(Transform::Ready),
        3 => Managed::First(Transform::Named),
        4 => Managed::First(Transform::Denied),
        5 => Managed::First(Transform::Invalid),
        _ => Managed::First(Transform::Unmeasured),
    };
    let mode: u32 = kani::any();
    let Some(step) = icm_step(current, managed, mode) else {
        assert!(mode == 2 && current != 2 && managed == Managed::First(Transform::Unmeasured));
        return;
    };
    assert!(step.next == 1 || step.next == 2 || step.next == 4);
    match mode {
        3 => assert_eq!(step, IcmStep { next: current, answer: current, error: IcmError::Keep }),
        1 | 4 => assert_eq!(step, IcmStep { next: mode, answer: 1, error: IcmError::Keep }),
        2 if current == 2 => assert_eq!(step, IcmStep { next: 2, answer: 1, error: IcmError::Keep }),
        2 => {
            let works = managed != Managed::Section && managed != Managed::First(Transform::Invalid);
            assert_eq!((step.next, step.answer), if works { (2, 1) } else { (1, 0) });
            assert_eq!(step.error == IcmError::Keep, managed == Managed::Before);
            assert_eq!(step.error == IcmError::Set(WinError::SUCCESS), managed == Managed::First(Transform::Ready));
        }
        _ => assert_eq!(step, IcmStep { next: current, answer: 0, error: IcmError::Set(WinError::INVALID_PARAMETER) }),
    }
}
