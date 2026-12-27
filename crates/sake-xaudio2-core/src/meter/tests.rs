//! 音量メーターの性質。

use proptest::prelude::*;

use super::{Asked, Level, Locked, Meter, Other, Support, Unreadable, lockable, measure, supports};

fn float(channels: u16, rate: u32) -> Asked {
    Asked { tag: 3, channels, rate, average: 0, align: 0, bits: 32, extended: None }
}

fn bytes(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|value| value.to_le_bytes()).collect()
}

proptest! {
    #[test]
    fn a_valid_format_is_accepted_only_when_it_matches(channels in 1..=64u16, rate in 1_000..=200_000u32, other_channels in 1..=64u16, other_rate in 1_000..=200_000u32) {
        let other = Other { channels: other_channels, rate: other_rate };
        let answer = supports(float(channels, rate), other);
        prop_assert_eq!(answer == Support::Supported, channels == other_channels && rate == other_rate);
        prop_assert!(answer != Support::Invalid);
    }

    #[test]
    fn lock_takes_float_formats_of_the_same_width(channels in 1..=64u16, other in 1..=64u16, rate in 1_000..=200_000u32) {
        prop_assert_eq!(lockable(float(channels, rate), float(other, 48_000)), channels == other);
        let pcm = Asked { tag: 1, ..float(channels, rate) };
        prop_assert!(!lockable(pcm, float(channels, rate)));
    }

    #[test]
    fn levels_are_the_peak_and_root_mean_square(samples in prop::collection::vec(-4.0f32..4.0, 0..48), width in 1..=4u16) {
        let locked = Locked { channels: width, frames: 480 };
        let samples = samples.chunks_exact(usize::from(width)).flatten().copied().collect::<Vec<_>>();
        for (channel, level) in measure(&bytes(&samples), locked).into_iter().enumerate() {
            let own: Vec<f32> = samples.iter().skip(channel).step_by(usize::from(width)).copied().collect();
            if own.is_empty() {
                prop_assert_eq!(level, Level { peak: 0xFFC0_0000, rms: 0 });
                continue;
            }
            let peak = own.iter().fold(0.0f32, |most, value| most.max(value.abs()));
            let sum = own.iter().fold(0.0f32, |sum, value| sum + value * value);
            prop_assert_eq!(level.peak, peak.to_bits());
            prop_assert_eq!(level.rms, (sum / 480.0).sqrt().to_bits());
        }
    }

    #[test]
    fn a_locked_meter_starts_at_zero(channels in 1..=8u16, value in -1.0f32..1.0) {
        let mut meter = Meter::new();
        meter.process(Some(&bytes(&[value])));
        prop_assert_eq!(meter.levels(1), Err(Unreadable::Unlocked));
        meter.lock(Locked { channels, frames: 480 });
        let zero = vec![Level::default(); usize::from(channels)];
        prop_assert_eq!(meter.levels(u32::from(channels)), Ok(zero.as_slice()));
        meter.process(Some(&bytes(&vec![value; usize::from(channels)])));
        meter.process(None);
        prop_assert_eq!(meter.levels(u32::from(channels)), Ok(zero.as_slice()));
        meter.process(Some(&bytes(&vec![value; usize::from(channels)])));
        meter.reset();
        prop_assert_eq!(meter.levels(u32::from(channels)), Ok(zero.as_slice()));
        meter.unlock();
        prop_assert_eq!(meter.levels(1), Err(Unreadable::Unlocked));
    }

    #[test]
    fn more_channels_than_locked_are_refused(channels in 1..=8u16, asked in 0..16u32) {
        let mut meter = Meter::new();
        meter.lock(Locked { channels, frames: 480 });
        prop_assert_eq!(meter.levels(asked).is_ok(), asked <= u32::from(channels));
    }

    #[test]
    fn references_count_up_and_down(more in 0..20u32) {
        let mut meter = Meter::new();
        for at in 0..more {
            prop_assert_eq!(meter.add_ref(), at.saturating_add(2));
        }
        for at in (0..=more).rev() {
            prop_assert_eq!(meter.release(), at);
        }
    }
}

#[test]
fn registration_has_the_measured_layout() {
    proptest::proptest!(|(padding in 22_usize..512)| {
        let bytes = super::registration();
        proptest::prop_assert_eq!(bytes.len(), 1068);
        // 名前 (11 文字) の後ろは欄の終わりまで 0。
        let at = 16_usize.saturating_add(padding.saturating_add(1) % 512);
        proptest::prop_assert!(padding.saturating_add(1) >= 512 || bytes.get(at) == Some(&0));
        proptest::prop_assert_eq!(bytes.get(16..22), Some(&[b'V', 0, b'o', 0, b'l', 0][..]));
        proptest::prop_assert_eq!(bytes.get(1040..1052), Some(&[1, 0, 0, 0, 0, 0, 0, 0, 0x3F, 0, 0, 0][..]));
    });
}
