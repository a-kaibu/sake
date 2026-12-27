//! 形式の受け付けと、16 ビットへの直しの試験。

use super::{Layout, PLAIN_LEN, RATE, Sample, Shape, Verdict, mix, narrowed};
use crate::wasapi::format::Converted;
use proptest::prelude::*;

/// 混ぜる形式の 40 バイトを読み直すと、受け入れる浮動小数点の形式になる。
#[test]
fn the_mix_format_reads_back_as_an_accepted_float() {
    let bytes = mix();
    let (plain, extra) = bytes.split_first_chunk::<PLAIN_LEN>().map_or_default(|(plain, rest)| (*plain, rest.first_chunk::<22>().copied()));
    assert_eq!(bytes.len(), 40);
    assert_eq!(Shape::read(&plain, extra.as_ref()).map(Shape::verdict), Some(Ok(Verdict::Accepted(Sample::Float))));
    assert_eq!(Shape::read(&plain, None), None);
}

/// どの表し方のサンプルも、上の 16 ビットに直る。
#[test]
fn every_sample_shape_is_narrowed_to_sixteen_bits() {
    assert_eq!(Sample::Eight.sixteen(&[0x80, 0xFF, 0]), [0, 0, 0, 0x7F, 0, 0x80]);
    assert_eq!(Sample::Sixteen.sixteen(&[1, 2, 3, 4]), [1, 2, 3, 4]);
    assert_eq!(Sample::TwentyFour.sixteen(&[1, 2, 3, 4, 5, 6]), [2, 3, 5, 6]);
    assert_eq!(Sample::ThirtyTwo.sixteen(&[1, 2, 3, 4]), [3, 4]);
    assert_eq!(Sample::Float.sixteen(&0.5f32.to_le_bytes()), 0x4000i16.to_le_bytes());
}

/// 浮動小数点の値は 32768 倍して丸めた 16 ビットの値になる。
#[test]
fn floats_are_scaled_rounded_and_clamped() {
    for (value, wanted) in [(0.0f32, 0i16), (1.0, i16::MAX), (-1.0, i16::MIN), (2.0, i16::MAX), (-9.0, i16::MIN), (0.25, 0x2000), (-0.25, -0x2000), (1.0 / 65536.0, 1), (1.0 / 65537.0, 0), (f32::NAN, 0), (f32::INFINITY, i16::MAX), (f32::NEG_INFINITY, i16::MIN)] {
        assert_eq!(narrowed(value.to_bits()), wanted, "{value}");
    }
}

proptest! {
    /// 混ぜる形式の周波数だけを変えると、受け入れるのは 48000 Hz のときだけ。
    #[test]
    fn another_rate_is_not_the_mix_format(rate in 1_u32..400_000) {
        let mut bytes = mix();
        bytes.splice(4..8, rate.to_le_bytes());
        bytes.splice(8..12, rate.saturating_mul(8).to_le_bytes());
        let (plain, extra) = bytes.split_first_chunk::<PLAIN_LEN>().map_or_default(|(plain, rest)| (*plain, rest.first_chunk::<22>().copied()));
        let wanted = if rate == RATE { Verdict::Accepted(Sample::Float) } else { Verdict::Different };
        prop_assert_eq!(Shape::read(&plain, extra.as_ref()).map(Shape::verdict), Some(Ok(wanted)));
    }

    #[test]
    fn frames_have_whole_bytes(frames: u32) {
        let wide = u64::from(frames).saturating_mul(4);
        prop_assert_eq!(Layout::mixed(Sample::Sixteen).bytes(frames).map(u64::from), u32::try_from(wide).ok().map(u64::from));
    }

    /// 直した後は、揃ったサンプルごとに 2 バイト。
    #[test]
    fn a_narrowed_run_is_two_bytes_a_sample(bytes in proptest::collection::vec(any::<u8>(), 0..64), which in 0_usize..5) {
        let (sample, width) = [(Sample::Eight, 1), (Sample::Sixteen, 2), (Sample::TwentyFour, 3), (Sample::ThirtyTwo, 4), (Sample::Float, 4)][which.min(4)];
        let whole = bytes.len().checked_div(width).unwrap_or(0);
        let kept = if width == 2 { bytes.len() } else { whole.saturating_mul(2) };
        prop_assert_eq!(sample.sixteen(&bytes).len(), kept);
    }
}

#[test]
fn converted_formats_follow_the_measured_table() {
    let read = |tag: u16, channels: u16, rate: u32, bits: u16| {
        let align = channels.wrapping_mul(bits.wrapping_div(8));
        let mut plain = [0u8; PLAIN_LEN];
        let average = rate.wrapping_mul(u32::from(align));
        let fields = tag.to_le_bytes().into_iter().chain(channels.to_le_bytes()).chain(rate.to_le_bytes()).chain(average.to_le_bytes()).chain(align.to_le_bytes()).chain(bits.to_le_bytes());
        for (to, from) in plain.iter_mut().zip(fields) {
            *to = from;
        }
        Shape::read(&plain, None).map(Shape::converted)
    };
    assert_eq!(read(1, 1, 44_100, 8), Some(Converted::Accepted { layout: Layout { sample: Sample::Eight, channels: 1 }, rate: 44_100 }));
    assert_eq!(read(1, 3, 44_100, 16), Some(Converted::Refused(0x8007_0057)));
    assert_eq!(read(6, 1, 8_000, 8), Some(Converted::Refused(0x8889_0008)));
    assert_eq!(read(1, 2, 2, 16), Some(Converted::Refused(0x8889_0008)));
    assert_eq!(read(1, 2, 44_101, 16), Some(Converted::Unmeasured));
}

proptest! {
    /// どんな欄でも、受けるのはチャンネルと周波数が 0 でなく、区画の大きさを数えられる形だけ。
    #[test]
    fn an_accepted_conversion_has_a_measured_rate(plain in any::<[u8; PLAIN_LEN]>()) {
        if let Some(Converted::Accepted { layout, rate }) = Shape::read(&plain, None).map(Shape::converted) {
            prop_assert!((1..=2).contains(&layout.channels) && crate::wasapi::convert::least(rate, crate::wasapi::convert::Quality::Fast).is_some());
        }
    }
}
