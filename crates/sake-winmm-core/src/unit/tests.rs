use proptest::prelude::*;

use super::Unit;

/// Windows 実機の長さ: 8000 バイト毎秒の 2000 フレームは 250 ミリ秒、22050 Hz の 2000 フレームは 91 ミリ秒。
#[test]
fn lengths_match_windows() {
    assert_eq!(Unit::Millis.measure(2000, 8000, 1), 250);
    assert_eq!(Unit::Millis.measure(8000, 88200, 4), 91);
    assert_eq!(Unit::Samples.measure(8000, 88200, 4), 2000);
    assert_eq!(Unit::Millis.place(100, 8000, 1), 800);
}

/// どの単位でも。
fn units() -> impl Strategy<Value = Unit> {
    prop_oneof![Just(Unit::Millis), Just(Unit::Bytes), Just(Unit::Samples)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 直した位置はフレームの初めで、値が大きいほど手前にならない。
    #[test]
    fn placed_positions_are_whole_frames_and_keep_their_order(unit in units(), one in any::<u32>(), other in any::<u32>(), rate in 1..200_000u32, block in 1..8u32) {
        let (low, high) = (one.min(other), one.max(other));
        let (first, second) = (unit.place(low, rate, block), unit.place(high, rate, block));
        prop_assert_eq!(first.checked_rem(block), Some(0));
        prop_assert!(first <= second);
        prop_assert!(unit.measure(low, rate, block) <= unit.measure(high, rate, block));
    }

    /// 一秒のバイト数の位置は、上限までは千ミリ秒の一続きに一致する。
    #[test]
    fn whole_seconds_are_exact(seconds in 0..1000u32, rate in 1..100_000u32) {
        let bytes = seconds.saturating_mul(rate);
        prop_assert_eq!(Unit::Millis.measure(bytes, rate, 1), seconds.saturating_mul(1000));
        prop_assert_eq!(Unit::Millis.place(seconds.saturating_mul(1000), rate, 1), bytes);
    }
}
