//! XAudio2 の計算の性質。知らせの順と標本の値は guest/xaudio*.golden が確かめる。

use crate::adpcm::Adpcm;
use crate::engine::climbs;
use crate::voice::Filter;
use crate::format::{Compression, Sample, Speakers, Verdict, Wave, Wide};
use crate::quantum::{Elapsed, PassNumber, Quantum};
use crate::pace::{Pace, Walk};
use crate::units::{Frames, Rate, Ratio};

/// 任意の拍の長さ。
fn quantum() -> Quantum {
    if kani::any() { Quantum::Hundredth } else { Quantum::Thousand24 }
}

/// 任意の標本の表し方。
fn sample() -> Sample {
    match kani::any::<u8>() {
        0 => Sample::Unsigned8,
        1 => Sample::Signed16,
        2 => Sample::Signed24,
        3 => Sample::Signed32,
        _ => Sample::Float32,
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn xaudio2_samples_stay_in_range() {
    let (sample, bytes) = (sample(), kani::any::<[u8; 4]>());
    let value = sample.value(&bytes);
    if sample == Sample::Float32 {
        assert_eq!(value.to_bits(), u32::from_le_bytes(bytes));
    } else {
        assert!((-1.0..=1.0).contains(&value));
    }
    assert_eq!(Sample::Unsigned8.value(&[0x80]).to_bits(), 0);
}

#[kani::proof]
#[kani::unwind(33)]
fn xaudio2_accepted_formats_agree() {
    let wide = kani::any::<bool>().then(|| Wide { valid: kani::any(), mask: kani::any(), kind: kani::any() });
    let wave = Wave { tag: kani::any(), channels: kani::any(), rate: kani::any(), average: kani::any(), align: kani::any(), bits: kani::any(), extra: kani::any(), wide, adpcm: kani::any::<bool>().then(|| Adpcm { frames: kani::any(), count: kani::any(), pairs: kani::any() }) };
    let tag = wide.map_or(Some(wave.tag), |wide| wide.kind);
    match wave.verdict() {
        Verdict::Accepted(format) if format.grain() > 1 => {
            assert!(tag == Some(2) && wave.bits == 4 && wave.extra == 32 && format.channels().count() <= 2);
            assert_eq!((format.align(), format.sample()), (u32::from(wave.align), Sample::Signed16));
            assert!(format.grain().is_power_of_two() && (32..=512).contains(&format.grain()));
        }
        Verdict::Accepted(format) => {
            assert!((1..=64).contains(&format.channels().count()) && (1_000..=200_000).contains(&format.rate().hertz()));
            assert!(matches!((tag, wave.bits, format.sample()), (Some(1), 8, Sample::Unsigned8) | (Some(1), 16, Sample::Signed16) | (Some(1), 24, Sample::Signed24) | (Some(1), 32, Sample::Signed32) | (Some(3), 32, Sample::Float32)));
            assert_eq!(format.align() * 8, u32::from(format.channels().count()) * u32::from(wave.bits));
            assert_eq!((format.rate().hertz(), format.channels().count(), format.align()), (wave.rate, wave.channels, u32::from(wave.align)));
            if let Some(wide) = wide {
                assert!(wave.extra >= 22 && wide.valid <= wave.bits);
                assert!(wide.mask == 0 || wide.mask.count_ones() == u32::from(wave.channels));
            } else {
                assert!(format.speakers() == Speakers::Usual);
            }
        }
        Verdict::Compressed(Compression::Wma) => assert!(matches!(tag, Some(0x161 | 0x162 | 0x166))),
        Verdict::Refused => assert!(!(wide.is_none() && tag == Some(1) && wave.bits == 16 && wave.channels == 2 && wave.rate == 44_100 && wave.align == 4 && wave.average == 176_400)),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_rates_are_whole_passes() {
    let (quantum, rate): (_, u32) = (quantum(), kani::any());
    let Some(asked) = Rate::new(rate) else { return };
    let whole = quantum.rate(asked);
    let (kept, frames) = (whole.hertz(), quantum.frames(whole).0);
    assert!(kept != 0 && kept.abs_diff(rate) < 375);
    assert!(kept <= rate || kept < 32_375);
    match quantum {
        Quantum::Hundredth => assert_eq!(frames * 100, kept),
        Quantum::Thousand24 => assert_eq!(frames * 375, kept * 8),
    }
    assert_eq!(quantum.rate(whole), whole);
}

/// `quantum` の、4096 番目までの拍の始まりと終わりを数える。
fn count_passes(quantum: Quantum) {
    let count = u64::from(kani::any::<u16>() >> 4);
    let (first, next) = (quantum.starts(PassNumber(count)), quantum.starts(PassNumber(count + 1)));
    assert!(first < next);
    assert_eq!(quantum.reached(first), PassNumber(count));
    assert_eq!(quantum.reached(Elapsed(next.0 - 1)), PassNumber(count));
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_passes_are_counted() {
    count_passes(Quantum::Hundredth);
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_long_passes_are_counted() {
    count_passes(Quantum::Thousand24);
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_ratios_are_bounded() {
    let (asked, most): (f32, f32) = (kani::any(), kani::any());
    let Some(most) = Ratio::new(most) else { return };
    let ratio = Ratio::clamped(asked, most);
    assert!(Ratio::new(ratio.value()) == Some(ratio) && ratio.value() <= most.value());
    assert!(!(Ratio::LEAST.value()..=most.value()).contains(&asked) || ratio.value() == asked);
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_steps_are_positive() {
    let (rate, ratio, out) = (Rate::new(kani::any()), Ratio::new(kani::any()), Rate::new(kani::any()));
    let (Some(rate), Some(ratio), Some(out)) = (rate, ratio, out) else { return };
    // 進みの保存は、有限の正の比だけを読む。
    let pace = Pace::new(rate, ratio, out, Frames(480), Walk::Single);
    assert!(pace.positive());
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_sends_climb() {
    let (from, by, to): (u32, u32, Option<u32>) = (kani::any(), kani::any(), kani::any());
    assert!(!climbs(Some(from), Some(from)));
    assert!(!(climbs(Some(from), Some(by)) && climbs(Some(by), Some(from))));
    assert!(!(climbs(Some(from), Some(by)) && climbs(Some(by), to)) || climbs(Some(from), to));
    assert!(climbs(None, to) && climbs(Some(from), None));
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_filters_are_bounded() {
    let (kind, frequency, damping): (u32, f32, f32) = (kani::any(), kani::any(), kani::any());
    let bounded = kind <= 5 && frequency >= 0.0 && frequency <= 1.0 && damping > 0.0 && damping <= 1.5;
    assert_eq!(Filter::new(kind, frequency, damping).is_some(), bounded);
}
