//! 保護の答えの Kani の検証。

use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::{Place, protected};

/// 答えが TRUE なのは kernel32 だけで、最後のエラーは 0。断るのは、測っていない場所だけ。
#[kani::proof]
#[kani::unwind(1)]
fn sfc_protected() {
    let place = match kani::any::<u8>() {
        0 => Place::Outside,
        1 => Place::Kernel,
        2 => Place::Absent,
        _ => Place::Unmeasured,
    };
    let kernel = place == Place::Kernel;
    let expected = if kernel { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(WinError::ACCESS_DENIED, 0) };
    match protected(place) {
        Ok(answer) => assert!(place != Place::Unmeasured && answer == expected),
        Err(_) => assert!(place == Place::Unmeasured),
    }
}
