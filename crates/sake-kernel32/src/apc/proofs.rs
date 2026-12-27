//! 手続きを積めないハンドルの証明。Windows 実機との照合は guest/apcwait.c の縦断試験。

use crate::apc::live;
use sake::win::error::WinError;
use crate::priority::Aimed;

/// 動いているスレッドを指さないハンドルは、指すものごとに別の最後のエラーで断る。
#[kani::proof]
#[kani::unwind(1)]
fn apc_targets_refused() {
    assert_eq!(live(Aimed::Exited).err(), Some(WinError::GEN_FAILURE));
    assert_eq!(live(Aimed::Forbidden).err(), Some(WinError::ACCESS_DENIED));
    assert_eq!(live(Aimed::NotThread).err(), Some(WinError::INVALID_HANDLE));
}
