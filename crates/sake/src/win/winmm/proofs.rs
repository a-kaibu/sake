//! 時計の整数と x86 の戻り語の性質。実行時の配送とレジスタの縦断試験は別。
use kome::Instant;

use super::timer::tick_count_millis;
use crate::win::calls::return_words_64;

#[kani::proof]
#[kani::unwind(1)]
fn tick_words_round_trip() {
    let value: u64 = kani::any();
    let (low, high) = return_words_64(value);
    assert_eq!((u64::from(high) << 32) | u64::from(low), value);
    assert_eq!(u64::from(low), value % (1u64 << 32));
}

#[kani::proof]
#[kani::unwind(1)]
fn tick_clock_rounding_stays_monotonic() {
    let earlier: u64 = kani::any();
    let later: u64 = kani::any();
    kani::assume(earlier <= later);
    let before = tick_count_millis(Instant::from_nanos(earlier));
    let after = tick_count_millis(Instant::from_nanos(later));
    assert!(before <= after);
    let elapsed = later / 1_000_000;
    assert!(after <= elapsed.saturating_add(1));
    assert!(elapsed <= after.saturating_add(16));
}
