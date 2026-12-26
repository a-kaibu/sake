//! 受ける形式と、標本の値。

use proptest::prelude::*;

use crate::adpcm::Adpcm;
use super::{Compression, EXTENSIBLE, Sample, Speakers, Verdict, Wave, Wide, mask_of};
use crate::pace::Walk;
use crate::units::{Channels, Rate};

/// 詰めて並べた形式。
fn wave(tag: u16, channels: u16, rate: u32, bits: u16) -> Wave {
    let align = channels.wrapping_mul(bits / 8);
    Wave { tag, channels, rate, average: rate.wrapping_mul(u32::from(align)), align, bits, extra: 0, wide: None, adpcm: None }
}

/// `wave` を拡張の形式にしたもの。
fn wide(tag: u16, wave: Wave, valid: u16, mask: u32) -> Wave {
    Wave { tag: EXTENSIBLE, extra: 22, wide: Some(Wide { valid, mask, kind: Some(tag) }), ..wave }
}

/// 整数の 8・16・24・32 ビットと単精度を受け、欄の合わないものを断る。
#[test]
fn packed_integers_and_floats_are_accepted() {
    for (tag, bits, sample, walk) in [(1, 8, Sample::Unsigned8, Walk::Single), (1, 16, Sample::Signed16, Walk::Stereo16), (1, 24, Sample::Signed24, Walk::Single), (1, 32, Sample::Signed32, Walk::Single), (3, 32, Sample::Float32, Walk::Single)] {
        let Verdict::Accepted(format) = wave(tag, 2, 44_100, bits).verdict() else { panic!("{bits} ビット") };
        assert_eq!((format.sample(), format.walk(), format.speakers()), (sample, walk, Speakers::Usual));
        assert_eq!((format.rate(), format.channels(), format.align()), (Rate::new(44_100).unwrap(), Channels::STEREO, u32::from(bits) / 4));
        assert_eq!(format.at_rate(Rate::DEFAULT).rate(), Rate::DEFAULT);
    }
    let good = wave(1, 2, 44_100, 16);
    for wrong in [
        Wave { tag: 0, ..good },
        Wave { average: 1, ..good },
        Wave { align: 2, ..good },
        wave(1, 0, 44_100, 16),
        wave(1, 65, 44_100, 16),
        wave(1, 2, 999, 16),
        wave(1, 2, 200_001, 16),
        wave(1, 2, 44_100, 12),
        wave(3, 2, 44_100, 16),
    ] {
        assert_eq!(wrong.verdict(), Verdict::Refused, "{wrong:?}");
    }
}

/// 拡張の形式は、話者の数と、使うビットの数も合わなければならない。
#[test]
fn extensible_formats_need_matching_speakers() {
    let good = wave(1, 2, 48_000, 16);
    let speakers = |mask| match wide(1, good, 16, mask).verdict() {
        Verdict::Accepted(format) => Some(format.speakers()),
        Verdict::Refused | Verdict::Compressed(_) => None,
    };
    assert_eq!([speakers(0), speakers(3), speakers(0x30), speakers(1), speakers(7)], [Some(Speakers::Usual), Some(Speakers::Usual), Some(Speakers::Chosen), None, None]);
    assert_eq!(wide(1, good, 24, 3).verdict(), Verdict::Refused);
    assert_eq!(wide(1, good, 12, 3).verdict(), Verdict::Refused);
    assert_eq!(Wave { extra: 21, ..wide(1, good, 16, 3) }.verdict(), Verdict::Refused);
    let mut strange = wide(1, good, 16, 3);
    strange.wide = Some(Wide { valid: 16, mask: 3, kind: None });
    assert_eq!(strange.verdict(), Verdict::Refused);
    assert_eq!(wave(0x161, 2, 44_100, 16).verdict(), Verdict::Compressed(Compression::Wma));
}

/// GetChannelMask の答えは、チャンネルの数だけの話者。
#[test]
fn speaker_masks_have_one_bit_per_channel() {
    for count in 1..=64 {
        let mask = mask_of(Channels::new(count).unwrap());
        assert_eq!(mask.map(u32::count_ones), (count <= 8).then_some(count));
    }
}

proptest! {
    /// 整数の標本は、どの幅でも、上に寄せた 32 ビットの値の 2^31 分の 1。
    #[test]
    fn integers_are_scaled_by_their_width(value: i32) {
        let bytes = value.to_le_bytes();
        // 幅ごとに下のビットを捨てた値を、2 の冪だけの倍精度の割り算で比べる (32 ビットだけは単精度への丸めの分だけ離れる)。
        let near = |sample: Sample, bytes: &[u8], kept: i32, room: f64| {
            let [got] = sample.values(bytes)[..] else { return false };
            (f64::from(got) * 2_147_483_648.0 - f64::from(value & kept)).abs() <= room
        };
        prop_assert!(near(Sample::Signed16, &bytes[2..], !0xFFFF, 0.0));
        prop_assert!(near(Sample::Signed24, &bytes[1..], !0xFF, 0.0));
        prop_assert!(near(Sample::Signed32, &bytes, !0, 64.0));
        prop_assert!(near(Sample::Unsigned8, &[bytes[3] ^ 0x80], !0xFF_FFFF, 0.0));
        prop_assert_eq!(Sample::Float32.values(&bytes)[0].to_bits(), value.cast_unsigned());
    }

    /// 無音の並びは、どの幅でも、全ての値が 0 になる並び。単精度の負の 0 だけは、無音ではないが値は 0。
    #[test]
    fn silence_is_all_zeros(sample in prop::sample::select(vec![Sample::Unsigned8, Sample::Signed16, Sample::Signed24, Sample::Signed32, Sample::Float32]), bytes in proptest::collection::vec(prop_oneof![9 => Just(0u8), 1 => Just(0x80u8), 1 => any::<u8>()], 12)) {
        let zero = if sample == Sample::Unsigned8 { 0x80 } else { 0 };
        let bytes: Vec<u8> = bytes.into_iter().map(|byte| byte ^ zero).collect();
        prop_assert_eq!(sample.silent(&bytes), sample.values(&bytes).iter().all(|value| value.to_bits() == 0));
    }

    /// 話者の配置の旗は、チャンネルの数だけ立ち、その旗を書いた形式は既定の配置と読まれる。
    #[test]
    fn the_usual_mask_is_the_usual_layout(count in 1..=64u16) {
        let mask = Channels::new(u32::from(count)).and_then(mask_of);
        prop_assert_eq!(mask.map(u32::count_ones), (count <= 8).then_some(u32::from(count)));
        if let Some(mask) = mask {
            let Verdict::Accepted(format) = wide(1, wave(1, count, 48_000, 16), 16, mask).verdict() else { return Err(TestCaseError::fail("受ける形式")) };
            prop_assert_eq!(format.speakers(), Speakers::Usual);
        }
    }

    /// 並びの端の、一つの値に足りないバイトは読まない。
    #[test]
    fn leftover_bytes_are_ignored(bytes in proptest::collection::vec(any::<u8>(), 0..32)) {
        prop_assert_eq!(Sample::Signed24.values(&bytes).len(), bytes.len() / 3);
    }
}

/// Microsoft ADPCM の形式の欄。
fn adpcm(channels: u16, align: u16, frames: u16) -> Wave {
    let pairs = [[256, 0], [512, -256], [0, 0], [192, 64], [240, 0], [460, -208], [392, -232]];
    Wave { tag: 2, channels, rate: 48_000, average: 1, align, bits: 4, extra: 32, wide: None, adpcm: Some(Adpcm { frames, count: 7, pairs }) }
}

/// ADPCM は、ブロックの標本の数と nBlockAlign が合う、標準の 7 組の係数の 1・2 チャンネルを受ける (guest/xaudioadpcm.golden)。
#[test]
fn adpcm_blocks_are_checked() {
    let format = |wave: Wave| match wave.verdict() {
        Verdict::Accepted(format) => Some((format.align(), format.grain(), format.sample())),
        Verdict::Refused | Verdict::Compressed(_) => None,
    };
    assert_eq!(format(adpcm(1, 70, 128)), Some((70, 128, Sample::Signed16)));
    assert_eq!(format(adpcm(2, 140, 128)), Some((140, 128, Sample::Signed16)));
    assert_eq!(format(adpcm(1, 262, 512)), Some((262, 512, Sample::Signed16)));
    for wrong in [adpcm(1, 23, 34), adpcm(1, 8, 4), adpcm(1, 70, 127), adpcm(1, 70, 126), adpcm(3, 210, 128), Wave { extra: 33, ..adpcm(1, 70, 128) }, Wave { bits: 8, ..adpcm(1, 70, 128) }] {
        assert_eq!(wrong.verdict(), Verdict::Refused, "{wrong:?}");
    }
    let mut other = adpcm(1, 70, 128);
    other.adpcm = other.adpcm.map(|fields| Adpcm { count: 6, ..fields });
    assert_eq!(other.verdict(), Verdict::Refused);
    let mut other = adpcm(1, 70, 128);
    other.adpcm = other.adpcm.map(|mut fields| {
        fields.pairs[0][0] = 255;
        fields
    });
    assert_eq!(other.verdict(), Verdict::Refused);
}
