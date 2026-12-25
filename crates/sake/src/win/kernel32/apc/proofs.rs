//! 警告可能の指定と、手続きを積めないハンドルの証明。Windows 実機との照合は guest/apcwait.c の縦断試験。

use kome::Interruptible;

use super::{asked, live};
use crate::win::args::Bool32;
use crate::win::error::WinError;
use crate::win::kernel32::priority::Aimed;

/// 積まれた手続きが無いときに始める待ちは、全ての指定で、0 のときだけ手続きを受けない。
#[kani::proof]
#[kani::unwind(1)]
fn only_nonzero_is_alertable() {
    let alertable: u32 = kani::any();
    assert!(matches!(asked(Bool32(alertable)).interruptible(), Interruptible::No) == (alertable == 0));
}

/// 動いているスレッドを指さないハンドルは、指すものごとに別の最後のエラーで断る。
#[kani::proof]
#[kani::unwind(1)]
fn apc_targets_refused() {
    assert_eq!(live(Aimed::Exited).err(), Some(WinError::GEN_FAILURE));
    assert_eq!(live(Aimed::Forbidden).err(), Some(WinError::ACCESS_DENIED));
    assert_eq!(live(Aimed::NotThread).err(), Some(WinError::INVALID_HANDLE));
}
