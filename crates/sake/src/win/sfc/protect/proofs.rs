//! 保護の答えの Kani の検証。

use crate::win::error::WinError;
use super::{Place, protected};

/// 答えが TRUE なのは、最後のエラーが 0 のときだけ。断るのは、測っていない場所だけ。
#[kani::proof]
#[kani::unwind(1)]
fn sfc_protected() {
    let place = match kani::any::<u8>() {
        0 => Place::Outside,
        1 => Place::Kernel,
        2 => Place::Absent,
        _ => Place::Unmeasured,
    };
    match protected(place) {
        Some((answer, error)) => {
            assert!(place != Place::Unmeasured);
            assert!((answer == 1) == (place == Place::Kernel));
            assert!(error == if answer == 1 { WinError::SUCCESS } else { WinError::ACCESS_DENIED });
        }
        None => assert!(place == Place::Unmeasured),
    }
}
