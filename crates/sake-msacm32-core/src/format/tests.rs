//! 形式と流れの変換の性質。個々の値は guest/acm*.golden と比べる (sake の試験)。ここでは、どんな形式と長さでも保つ形 (標準の形の
//! 読み戻し、大きさの関係) を確かめる。

use std::num::NonZeroU32;

use proptest::collection::vec;
use proptest::prelude::*;

use super::{Adpcm, Codec, Conversion, Fields, Format, Head, Manner};
use crate::adpcm::{Care, Strides};
use crate::pcm::{Bits, Channels, Pcm};

fn codec() -> impl Strategy<Value = Codec> {
    prop_oneof![Just(Codec::Ima), Just(Codec::Ms)]
}

fn channels() -> impl Strategy<Value = Channels> {
    prop_oneof![Just(Channels::Mono), Just(Channels::Stereo)]
}

fn rate() -> impl Strategy<Value = NonZeroU32> {
    prop_oneof![Just(8000u32), Just(11025), Just(22050), Just(44100), Just(48000), 1..200_000u32, any::<u32>().prop_map(|rate| rate.max(1))].prop_map(|rate| NonZeroU32::new(rate).unwrap())
}

fn standard() -> impl Strategy<Value = Adpcm> {
    (codec(), channels(), rate()).prop_filter_map("平均が 32 ビットを越える", |(codec, channels, rate)| Adpcm::standard(codec, channels, rate))
}

/// 欄の頭の 16 バイトを四語にする。
fn words(bytes: &[u8]) -> [u32; 4] {
    let mut words = [0; 4];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    words
}

/// ADPCM と、同じチャンネルと周波数の 16 ビットの PCM の間の変換。
fn conversion() -> impl Strategy<Value = Conversion> {
    (standard(), prop_oneof![Just(Bits::Eight), Just(Bits::Sixteen)], any::<bool>()).prop_filter_map("実時間の圧縮は遅い形式を拒む", |(adpcm, bits, decode)| {
        let pcm = Format::Pcm(Pcm { channels: adpcm.channels, rate: adpcm.rate, bits });
        let (from, to) = if decode { (Format::Adpcm(adpcm), pcm) } else { (pcm, Format::Adpcm(adpcm)) };
        Conversion::new(&from, &to, Care::Best)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 標準の PCM の欄は、その PCM に読み戻る。
    #[test]
    fn standard_pcm_fields_read_back(channels in channels(), rate in rate(), bits in prop_oneof![Just(Bits::Eight), Just(Bits::Sixteen)]) {
        let fields = Fields::pcm(channels, rate.get(), bits);
        let expected = Format::Pcm(Pcm { channels, rate, bits });
        prop_assert_eq!(Head::new(Fields::new(words(&fields.bytes()))), Head::Pcm(Some(expected)));
    }

    /// 標準の ADPCM のバイトは、同じ形式に読み戻る。後ろの欄のどの 1 ビットを変えても拒み、平均のバイト数は何でもよい。
    #[test]
    fn standard_adpcm_bytes_read_back(adpcm in standard(), at: prop::sample::Index, bit in 0..8u8, average: u32) {
        let bytes = adpcm.bytes();
        let fields = Fields::new(words(&bytes));
        for fields in [fields, Fields { average, ..fields }] {
            let Head::Adpcm(extended) = Head::new(fields) else {
                return Err(TestCaseError::fail("ADPCM の欄でない"));
            };
            let (_, extra) = bytes.split_at(16);
            prop_assert_eq!(extended.extra_len(), extra.len());
            prop_assert_eq!(extended.check(extra), Some(Format::Adpcm(adpcm)));
            let mut changed = extra.to_vec();
            changed[at.index(extra.len())] ^= 1 << bit;
            prop_assert_eq!(extended.check(&changed), None);
            prop_assert_eq!(extended.check(&extra[1..]), None);
        }
    }

    /// ブロックのフレームの数は、頭の後の 4 ビットを一つずつ数えた数。IMA の二つのチャンネルは 8 バイトの組が割り切れること。
    #[test]
    fn block_frames_count_the_codes(codec in codec(), channels in channels(), align in prop_oneof![0..3000u16, any::<u16>()]) {
        let count = channels.count();
        let (head, kept) = match codec {
            Codec::Ima => (4u32, 1u32),
            Codec::Ms => (7, 2),
        };
        let data = u32::from(align).checked_sub(head.saturating_mul(count));
        let expected = data.filter(|&data| data > 0 && (codec == Codec::Ms || data.checked_rem(count.saturating_mul(4)) == Some(0))).map(|data| {
            let nibbles = data.saturating_mul(2);
            kept.saturating_add(nibbles.checked_div(count).unwrap_or(0))
        });
        prop_assert_eq!(codec.samples(channels, align), expected);
    }

    /// 標準の形式の平均のバイト数は、一秒のブロックのバイト数。
    #[test]
    fn standard_average_is_bytes_per_second(adpcm in standard()) {
        let fields = adpcm.fields();
        let frames = adpcm.samples;
        let exact = u128::from(fields.rate).saturating_mul(u128::from(fields.align)).checked_div(u128::from(frames));
        prop_assert_eq!(Some(u128::from(fields.average)), exact);
    }

    /// 変換は元の範囲だけを使い、出力の大きさに収まり、大きさの問いが答える数を越えない。
    #[test]
    fn conversion_stays_within_its_sizes(conversion in conversion(), source in vec(any::<u8>(), 0..3000), room in 0..20_000u32, whole: bool) {
        let mut strides = Strides::default();
        let converted = conversion.convert(&source, room, Manner { whole, care: Care::Best }, &mut strides).unwrap();
        let length = u32::try_from(source.len()).unwrap();
        prop_assert!(converted.used <= length);
        prop_assert!(converted.wrote <= room);
        prop_assert!(usize::try_from(converted.wrote).unwrap() <= converted.bytes.len());
        if let Some(needed) = conversion.forward(length) {
            prop_assert!(converted.wrote <= needed);
        }
    }

    /// 出力の大きさに合う元の大きさは、変換すると出力に収まる大きさになる。
    #[test]
    fn backward_fits_forward(conversion in conversion(), bytes in 0..1_000_000u32) {
        if let Some(source) = conversion.backward(bytes) {
            prop_assert!(conversion.forward(source).is_some_and(|needed| needed <= bytes));
        }
    }

    /// 作れた変換のうち、PCM どうしの変換だけが、符号化の装置を使わない。
    #[test]
    fn only_compressed_formats_need_a_codec(adpcm in standard(), rates in (rate(), any::<bool>()), bits in prop_oneof![Just(Bits::Eight), Just(Bits::Sixteen)], picks in any::<[bool; 2]>()) {
        let rate = if rates.1 { adpcm.rate } else { rates.0 };
        let [from, to] = picks.map(|compressed| if compressed { Format::Adpcm(adpcm) } else { Format::Pcm(Pcm { channels: adpcm.channels, rate, bits }) });
        if let Some(conversion) = Conversion::new(&from, &to, Care::Best) {
            prop_assert_eq!(conversion.by_codec(), [from, to].iter().any(|format| format.tag() != 1));
        }
    }
}
