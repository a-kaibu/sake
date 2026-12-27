//! 変換する流れの数え方の試験。

use super::{LEAST, Quality, consumed, frames, least};
use proptest::prelude::*;

#[test]
fn the_least_buffer_follows_the_measured_table() {
    assert_eq!(least(44_100, Quality::Default), Some(1036));
    assert_eq!(least(44_100, Quality::Fast), Some(984));
    assert_eq!(least(44_101, Quality::Fast), None);
    assert_eq!(frames(12_345_678, 8_000, Quality::Default), Some(9877));
    assert_eq!(frames(0, 8_000, Quality::Default), Some(242));
    assert_eq!(frames(200_000_000, 8_000, Quality::Default), Some(160_000));
}

#[test]
fn the_first_take_carries_the_filter() {
    assert_eq!(consumed(44_100, Quality::Default, 1), 1356);
    assert_eq!(consumed(44_100, Quality::Fast, 1), 1330);
    assert_eq!(consumed(96_000, Quality::Default, 1), 2943);
    assert_eq!(consumed(48_000, Quality::Default, 1), 1440);
    assert_eq!(consumed(22_050, Quality::Default, 2), 915);
}

proptest! {
    /// 測った周波数の最も少ない数は偶数で、質が良い方が多いか同じ。
    #[test]
    fn a_finer_filter_needs_at_least_as_much(rate in 0_u32..400_000) {
        let (fast, fine) = (least(rate, Quality::Fast), least(rate, Quality::Default));
        prop_assert_eq!(fast.is_some(), LEAST.iter().any(|(measured, ..)| *measured == rate));
        prop_assert!(fast <= fine && fine.is_none_or(|frames| frames.is_multiple_of(2)));
    }

    /// 初めの後は、周期ごとに 10 ミリ秒の分から 1 フレーム以内を取る。
    #[test]
    fn later_takes_are_ten_milliseconds(at in 0..LEAST.len(), fine in any::<bool>(), periods in 1_u64..100_000) {
        let (rate, ..) = LEAST[at];
        let quality = if fine { Quality::Default } else { Quality::Fast };
        let taken = consumed(rate, quality, periods.wrapping_add(1)).wrapping_sub(consumed(rate, quality, periods));
        let period = u64::from(rate).wrapping_div(100);
        prop_assert!(taken >= period && taken <= period.wrapping_add(1));
    }
}
