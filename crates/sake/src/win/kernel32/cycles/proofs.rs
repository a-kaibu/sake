//! 周期の待機可能タイマの、次の期限の計算の性質。Windows 実機との照合は guest/waitcycle.c の縦断試験。

use core::num::NonZeroU64;

use super::{Pace, Renewal};
use sake_kernel32_core::ticks::Lapse;
use crate::win::ticks::{TICK_PHASE_NANOS, expiry_nanos, passed_nanos};

/// 次の期限は、後の時刻より後で、そこから周期より遠くなく、前の期限から周期の倍数だけ後にある。
#[kani::proof]
#[kani::unwind(1)]
fn cycle_next_due() {
    let period = 20;
    let (due, after): (u64, u64) = (kani::any(), kani::any());
    kani::assume(due <= after && after < 1 << 16);
    let Some(length) = NonZeroU64::new(period) else { return };
    let next = Lapse { due, period: length, after }.next_due();
    assert!(next > after && next - after <= period);
    assert_eq!((next - due) % period, 0);
}

/// 過ぎた最後の割り込みは、今までで、今から間隔より遠くなく、期限以後の最初の割り込みと同じ格子に乗る。
#[kani::proof]
#[kani::unwind(1)]
fn cycle_passed_interrupt() {
    let interval = 15_625_000;
    let now: u64 = kani::any();
    kani::assume(now >= interval && now < 1 << 32);
    let Some(grid) = NonZeroU64::new(interval) else { return };
    let passed = passed_nanos(now, grid);
    assert!(passed <= now && now - passed < interval);
    assert_eq!((passed + TICK_PHASE_NANOS) % interval, 0);
}

/// 予約した割り込みが来るまでは何も変えない。過ぎれば、次の期限は過ぎた最後の割り込みより後で、`late` は予約した割り込みと過ぎた
/// 最後の割り込みが違い、その間にも期限があるとき。
#[kani::proof]
#[kani::unwind(1)]
fn cycle_renewal() {
    let (interval, period) = (15_625_000, 20_000_000);
    let (Some(grid), Some(length)) = (NonZeroU64::new(interval), NonZeroU64::new(period)) else { return };
    let (due, now): (u64, u64) = (kani::any(), kani::any());
    kani::assume(due < 1 << 28 && now < 1 << 28);
    let pace = Pace { due, period: length, interval: grid };
    let expiry = expiry_nanos(due, grid);
    let passed = passed_nanos(now, grid);
    match pace.renewal(now) {
        None => assert!(expiry > now),
        Some(Renewal { due: next, late }) => {
            assert!(expiry <= now && next > passed);
            assert!(next - passed <= period);
            assert!(!late || (passed > expiry && next - due > period));
        }
    }
}
