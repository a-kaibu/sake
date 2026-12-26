//! 待機可能タイマの期限・周期・旗の性質。Windows 実機との照合は guest/waittimer.c の縦断試験。

use super::{Negative, TimerFlags, cycle_period, due_nanos};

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

/// 周期は、負なら拒み、0 なら一度だけ、正ならそのミリ秒のナノ秒。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_periods() {
    let period: i32 = kani::any();
    match cycle_period(period) {
        Err(Negative) => assert!(period < 0),
        Ok(None) => assert_eq!(period, 0),
        Ok(Some(nanos)) => {
            assert!(period > 0);
            assert_eq!(nanos.get(), u64::from(period.unsigned_abs()) * 1_000_000);
        }
    }
}

/// 旗は 0 から 3 だけを受け取り、1 が手動、2 が高分解能。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_flags() {
    let word: u32 = kani::any();
    match TimerFlags::of(word) {
        Some(TimerFlags { manual, fine }) => {
            assert!(word <= 3);
            assert_eq!(manual, word % 2 == 1);
            assert_eq!(fine, word >= 2);
        }
        None => assert!(word > 3),
    }
}
