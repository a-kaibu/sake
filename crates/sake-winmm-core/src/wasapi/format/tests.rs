//! 形式の受け付けと、16 ビットへの直しの試験。

use super::{PLAIN_LEN, RATE, Sample, Shape, Verdict, mix, narrowed};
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
        prop_assert_eq!(Sample::Sixteen.bytes(frames).map(u64::from), u32::try_from(wide).ok().map(u64::from));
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
