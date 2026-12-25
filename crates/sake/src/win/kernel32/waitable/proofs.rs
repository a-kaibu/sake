//! 待機可能タイマの期限の計算 (`due_nanos`) と、期限から通知する時計の割り込みへの切り上げ (`expiry_nanos`) の
//! 性質。Windows 実機との照合は guest/waittimer.c の縦断試験。

use core::num::NonZeroU64;

use kome::SignalMode;

use super::{Grid, Negative, Recipe, cancel_reply, cycle_period, due_nanos, flagged, other_kind};
use crate::win::api::TRUE;
use crate::win::args::Period;
use crate::win::error::WinError;
use crate::win::ticks::{TICK_PHASE_NANOS, expiry_nanos};

/// 負の期限は今からの 100 ナノ秒の数、0 以上の期限は壁時計からの残り (過ぎていれば 0) で、溢れれば飽和する。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_due_nanos() {
    let wall: u64 = kani::any();
    let due: i64 = kani::any();
    let units = if due < 0 { due.unsigned_abs() } else if due.cast_unsigned() > wall { due.cast_unsigned() - wall } else { 0 };
    let expected = units.checked_mul(100).unwrap_or(u64::MAX);
    assert_eq!(due_nanos(wall, due), expected);
}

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

/// 旗は 0 から 3 だけを受け取り、1 が手動。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_flags() {
    let flags: u32 = kani::any();
    match flagged(flags) {
        Some(Recipe::Timer { mode, grid }) => {
            assert!(flags <= 3);
            assert_eq!(matches!(mode, SignalMode::Keep), flags % 2 == 1);
            assert_eq!(grid == Grid::Fine, flags >= 2);
        }
        Some(_) => panic!("タイマでない種類"),
        None => assert!(flags > 3),
    }
}

/// CancelWaitableTimer は動いていたタイマにも止まっていたタイマにも TRUE を返す。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_cancel_reply() {
    let armed: bool = kani::any();
    assert_eq!(cancel_reply(armed), TRUE);
}

/// 周期は、負なら拒み、0 なら一度だけ、正ならそのミリ秒のナノ秒。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_periods() {
    let period: i32 = kani::any();
    match cycle_period(Period(period)) {
        Err(Negative) => assert!(period < 0),
        Ok(None) => assert_eq!(period, 0),
        Ok(Some(nanos)) => {
            assert!(period > 0);
            assert_eq!(nanos.get(), u64::from(period.unsigned_abs()) * 1_000_000);
        }
    }
}

/// タイマでないハンドルは、2 のビットの権利が無いときだけ ERROR_ACCESS_DENIED。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_other_kinds() {
    let changes: bool = kani::any();
    assert_eq!(other_kind(changes), if changes { WinError::INVALID_HANDLE } else { WinError::ACCESS_DENIED });
}
