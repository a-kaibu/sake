use proptest::prelude::*;

use super::{LOWEST, STEPS, Volume, decibels_of, decibels_of_step, decibels_of_taken, scalar_of, step_of, taken};

/// Windows 実機の段の値とデシベルの組 (guest/wasapivolume.golden の一部)。
#[test]
fn the_curve_matches_windows() {
    for (scalar, decibels) in [(0x3c23_d70a_u32, 0xc286_fead_u32), (0x3e80_0000, 0xc1a7_eb4a), (0x3f00_0000, 0xc128_2336), (0x3f66_6666, 0xbfcc_9a54)] {
        assert_eq!(decibels_of(f32::from_bits(scalar)).to_bits(), decibels);
    }
    assert_eq!(scalar_of(-20.0).to_bits(), 0x3e88_acef);
    assert_eq!([scalar_of(LOWEST), scalar_of(0.0)], [0.0, 1.0]);
    assert_eq!([decibels_of(0.0), decibels_of(1.0)], [LOWEST, 0.0]);
}

#[test]
fn levels_outside_the_range_are_refused() {
    assert_eq!([-0.1, 0.0, 1.0, 1.1, f32::NAN].map(|value| taken(value, 0.0, 1.0)), [false, true, true, false, true]);
    assert_eq!([f32::NEG_INFINITY, -97.0, -96.0].map(|value| taken(value, LOWEST, 0.0)), [false, false, true]);
    assert_eq!(decibels_of_taken(f32::NAN).to_bits(), 0);
}

#[test]
fn steps_are_the_nearest_fiftieths() {
    assert_eq!([0.015, 0.03, 0.05, 0.27, 0.99, 1.0].map(|scalar| step_of(decibels_of(scalar))), [1, 1, 3, 14, 50, 50]);
    assert_eq!(decibels_of_step(0).to_bits(), LOWEST.to_bits());
    assert_eq!(decibels_of_step(200).to_bits(), 0);
}

#[test]
fn equal_channels_keep_the_leader() {
    let mut volume = Volume::default();
    assert!(volume.set_channel(1, -1.0) && volume.set_channel(0, -20.0));
    volume.set_master(LOWEST);
    volume.set_master(-10.0);
    assert_eq!(volume.channel(1), Some(-10.0));
}

#[test]
fn muting_twice_says_nothing_changed() {
    let mut volume = Volume::default();
    assert_eq!([volume.set_muted(1), volume.set_muted(1), volume.set_muted(2), volume.set_muted(0)], [true, false, true, true]);
    assert_eq!(volume.muted(), 0);
}

#[test]
fn the_amplitude_follows_the_decibels() {
    let mut volume = Volume::default();
    assert_eq!(volume.gains(), [1.0, 1.0]);
    assert!(volume.set_channel(1, -20.0));
    assert_eq!(volume.gains(), [1.0, 0.1]);
    volume.set_muted(1);
    assert_eq!(volume.gains(), [0.0, 0.0]);
}

proptest! {
    #[test]
    fn the_master_keeps_the_balance(left in LOWEST..=0.0, right in LOWEST..=0.0, master in LOWEST..=0.0) {
        let mut volume = Volume::default();
        prop_assert!(volume.set_channel(0, left) && volume.set_channel(1, right));
        prop_assert!(!volume.set_channel(2, left) && volume.channel(2).is_none());
        volume.set_master(master);
        prop_assert_eq!(volume.master().to_bits(), master.to_bits());
        let moved = [volume.channel(0), volume.channel(1)];
        prop_assert!(moved.iter().flatten().all(|decibels| (LOWEST..=0.0).contains(decibels) && *decibels <= master + 0.001));
    }

    #[test]
    fn prop_the_curve_and_steps_stay_in_range(decibels in LOWEST..=0.0, scalar in 0.0f32..=1.0, muted in 0u32..3) {
        prop_assert!((0.0..=1.0).contains(&scalar_of(decibels)));
        prop_assert!((LOWEST..=0.0).contains(&decibels_of(scalar)));
        prop_assert!((decibels_of_taken(scalar) - decibels_of(scalar)).abs() < f32::EPSILON);
        prop_assert!((scalar_of(decibels_of(scalar)) - scalar).abs() < 1.0e-6);
        let step = step_of(decibels);
        prop_assert!(step < STEPS);
        prop_assert_eq!(step_of(decibels_of_step(step)), step);
        let mut volume = Volume::default();
        prop_assert_eq!(volume.set_muted(muted), muted != 0);
        prop_assert!(volume.gains().iter().all(|gain| (0.0..=1.0).contains(gain)));
    }
}
