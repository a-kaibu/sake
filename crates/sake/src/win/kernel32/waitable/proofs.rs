//! 待機可能タイマの、期限から通知する時計の割り込みへの切り上げ (`expiry_nanos`) と、答えの性質。Windows 実機との照合は
//! guest/waittimer.c の縦断試験。

use core::num::NonZeroU64;

use super::{cancel_reply, other_kind};
use crate::win::api::TRUE;
use crate::win::error::WinError;
use crate::win::ticks::{TICK_PHASE_NANOS, expiry_nanos};

/// 期限 `due` を間隔 `interval` の割り込みへ切り上げた時刻は、期限以後で、位相を足すと間隔の倍数になり、期限から
/// 間隔より遠くない。
fn on_the_grid(interval: u64) {
    let Some(grid) = NonZeroU64::new(interval) else { return };
    let due: u64 = kani::any();
    kani::assume(due < 1 << 32);
    let at = expiry_nanos(due, grid);
    assert!(at >= due);
    assert!(at - due < interval);
    assert_eq!((at + TICK_PHASE_NANOS) % interval, 0);
}

/// timeBeginPeriod(1) の間隔 (1 ミリ秒) と既定の間隔 (15.625 ミリ秒) で、通知の時刻は割り込みの格子に乗る。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_expiry_on_the_grid() {
    on_the_grid(1_000_000);
    on_the_grid(15_625_000);
}

/// CancelWaitableTimer は動いていたタイマにも止まっていたタイマにも TRUE を返す。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_cancel_reply() {
    let armed: bool = kani::any();
    assert_eq!(cancel_reply(armed), TRUE);
}

/// タイマでないハンドルは、2 のビットの権利が無いときだけ ERROR_ACCESS_DENIED。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_other_kinds() {
    let changes: bool = kani::any();
    assert_eq!(other_kind(changes), if changes { WinError::INVALID_HANDLE } else { WinError::ACCESS_DENIED });
}
