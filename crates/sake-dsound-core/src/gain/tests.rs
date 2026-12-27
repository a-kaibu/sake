//! 音量とパンの性質。個々の値は guest/dsound.golden と比べる (sake の試験)。

use proptest::prelude::*;

use super::{Level, ONE, Shape, amplitude, apply, gain, primary_volume, scale};

#[test]
fn attenuation_matches_decibels() {
    assert_eq!(gain(0), ONE);
    assert_eq!(gain(-10_000), 0);
    // round(32768 × 10^(db/2000))。-6 dB はちょうど半分にはならない。
    for (db, expected) in [(-1, -32730), (-600, -16423), (-1000, -10362), (-2000, -3277), (-4000, -328)] {
        assert_eq!(scale(i16::MIN, gain(db)), expected);
    }
    let mut previous = ONE;
    for loss in 1_i32..=10_000 {
        let current = gain(-loss);
        assert!((0..previous).contains(&current));
        previous = current;
    }
}

#[test]
fn mono_preserves_silence_and_ignores_pan() {
    let mut bytes = [0, 28, 128, 228, 255];
    let original = bytes;
    apply(&mut bytes, Shape { bits: 8, channels: 1 }, Level { volume: 0, pan: 10_000 });
    assert_eq!(bytes, original);
    apply(&mut bytes, Shape { bits: 8, channels: 1 }, Level { volume: -2000, pan: -10_000 });
    assert_eq!(bytes, [115, 118, 128, 138, 141]);
    apply(&mut bytes, Shape { bits: 8, channels: 1 }, Level { volume: -10_000, pan: 0 });
    assert_eq!(bytes, [128; 5]);
    let mut words = [0, 128, 255, 127, 0, 0];
    apply(&mut words, Shape { bits: 16, channels: 1 }, Level { volume: -10_000, pan: 0 });
    assert_eq!(words, [0; 6]);
}

#[test]
fn stereo_applies_volume_and_pan() {
    let mut bytes = [0, 0, 255, 255];
    apply(&mut bytes, Shape { bits: 8, channels: 2 }, Level { volume: 0, pan: -10_000 });
    assert_eq!(bytes, [0, 128, 255, 128]);
    let mut words = [0, 128, 255, 127, 255, 127, 0, 128];
    let original = words;
    apply(&mut words, Shape { bits: 16, channels: 2 }, Level { volume: 0, pan: 0 });
    assert_eq!(words, original);
    apply(&mut words, Shape { bits: 16, channels: 2 }, Level { volume: 0, pan: 10_000 });
    assert_eq!(words, [0, 0, 255, 127, 0, 0, 0, 128]);
    // -20 dB に右寄せ 20 dB を重ねると左は 1/100、右は 1/10。
    let mut pcm = [10_000i16, -10_000, -10_000, 10_000].map(i16::to_le_bytes);
    apply(pcm.as_flattened_mut(), Shape { bits: 16, channels: 2 }, Level { volume: -2000, pan: 2000 });
    assert_eq!(pcm.map(i16::from_le_bytes), [100, -1000, -100, 1000]);
}

/// 100 分の 1 デシベルの音量の倍率を、浮動小数点で計算したもの。
fn ratio(db: i32) -> f64 {
    libm::pow(10.0, f64::from(db) / 2000.0)
}

fn db() -> impl Strategy<Value = i32> {
    prop_oneof![-10_000..=0i32, Just(0), Just(-10_000), -20..=0i32]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 固定小数点の倍率は、浮動小数点の倍率と 2^-31 の数倍しか違わない。
    #[test]
    fn gain_is_the_decibel_ratio(db in -9999..=0i32) {
        let found = f64::from(u32::try_from(gain(db)).unwrap()) / f64::from(1u32 << 31);
        prop_assert!((found - ratio(db)).abs() < 1e-6, "{} {} {}", db, found, ratio(db));
    }

    /// 16 ビットの二つのチャンネルは、左右の倍率を掛けた値 (1 以内) になる。一つのチャンネルはパンを見ない。
    #[test]
    fn each_channel_is_scaled_by_its_side(samples in proptest::collection::vec(any::<i16>(), 0..40), volume in db(), pan in -10_000..=10_000i32) {
        let samples: Vec<i16> = samples.as_chunks::<2>().0.iter().flatten().copied().collect();
        let mut bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        apply(&mut bytes, Shape { bits: 16, channels: 2 }, Level { volume, pan });
        let sides = [volume.saturating_sub(pan.max(0)), volume.saturating_add(pan.min(0))];
        for (at, (found, original)) in bytes.as_chunks::<2>().0.iter().zip(&samples).enumerate() {
            let side = sides.get(at % 2).copied().unwrap_or(0);
            let factor = if volume == -10_000 || side <= -10_000 { 0.0 } else { ratio(side) };
            let expected = f64::from(*original) * factor;
            prop_assert!((f64::from(i16::from_le_bytes(*found)) - expected).abs() <= 1.0, "{} {} {}", original, side, expected);
        }
        let mut mono: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        let mut centred = mono.clone();
        apply(&mut mono, Shape { bits: 16, channels: 1 }, Level { volume, pan });
        apply(&mut centred, Shape { bits: 16, channels: 1 }, Level { volume, pan: 0 });
        prop_assert_eq!(mono, centred);
    }
}

/// windows-2025 で SetVolume の直後の GetVolume が返した組。
#[test]
fn primary_volume_matches_windows() {
    let measured = [
        (0, 0), (-1, -10), (-24, -10), (-25, -20), (-99, -90), (-101, -90), (-600, -590), (-1000, -990),
        (-6000, -5990), (-6435, -6450), (-7000, -7030), (-8000, -8070), (-9000, -9030), (-9044, -9030),
        (-9045, -9630), (-9644, -9630), (-9645, -9640), (-10000, -9640),
    ];
    for (set, got) in measured {
        assert_eq!(primary_volume(set), got, "SetVolume({set})");
    }
    let mut last = 0;
    for set in (-10_000..=0).rev() {
        let got = primary_volume(set);
        assert!((-9640..=last).contains(&got) && got % 10 == 0, "SetVolume({set}) -> {got}");
        last = got;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 覚える音量は、振幅が渡した音量と一段も違わず、同じ振幅になる一番小さい音の段で、小さい音量ほど小さい。
    #[test]
    fn a_primary_volume_is_the_quietest_step_of_its_amplitude(one in -9040..0i32, other in db()) {
        let kept = primary_volume(one);
        prop_assert!(kept < 0 && kept % 10 == 0);
        let (asked, given) = (amplitude(one.saturating_neg()), amplitude(kept.saturating_neg()));
        prop_assert!((asked - given).abs() <= asked * 0.018 + 1.0, "{} {}", asked, given);
        prop_assert!(amplitude(kept.saturating_neg().saturating_add(10)) < given);
        let quieter = primary_volume(one.min(other));
        prop_assert!(quieter <= primary_volume(one.max(other)) && quieter <= kept);
    }
}
