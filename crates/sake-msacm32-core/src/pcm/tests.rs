//! PCM の変換の性質。個々の値は guest/acmpcm.golden と比べる (sake の試験)。ここでは、どんな形式と長さでも保つ大きさの関係を確かめる。

use std::num::NonZeroU32;

use proptest::collection::vec;
use proptest::prelude::*;

use super::{Bits, Channels, Pcm, convert, fitting, heights, push, size};

fn pcm() -> impl Strategy<Value = Pcm> {
    let channels = prop_oneof![Just(Channels::Mono), Just(Channels::Stereo)];
    let bits = prop_oneof![Just(Bits::Eight), Just(Bits::Sixteen)];
    let rate = prop_oneof![Just(8000u32), Just(11025), Just(22050), Just(44100), Just(48000), 1..200_000u32];
    (channels, rate, bits).prop_map(|(channels, rate, bits)| Pcm { channels, rate: NonZeroU32::new(rate).unwrap(), bits })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]
    /// 8 ビットの標本は高さにして戻すと同じで、16 ビットはそのまま。
    #[test]
    fn heights_write_back_the_same_bytes(bits in prop_oneof![Just(Bits::Eight), Just(Bits::Sixteen)], mut bytes in vec(any::<u8>(), 0..100)) {
        if bits == Bits::Sixteen {
            bytes.truncate(bytes.len() & !1);
        }
        let mut written = Vec::new();
        for level in heights(bits, &bytes) {
            push(&mut written, bits, level);
        }
        prop_assert_eq!(written, bytes);
    }

    /// 変換は全てのフレームだけを使い、出力は出力の大きさにも、使った分の大きさの答えにも収まる。
    #[test]
    fn conversion_stays_in_the_room(from in pcm(), to in pcm(), source in vec(any::<u8>(), 0..400), room in 0..2000u32) {
        let converted = convert(from, to, &source, room).unwrap();
        let frames = converted.used.checked_div(from.frame()).unwrap();
        prop_assert_eq!(converted.used.checked_rem(from.frame()), Some(0));
        prop_assert_eq!(u64::from(frames), fitting(from, to, room).min(u64::try_from(source.len()).unwrap().checked_div(u64::from(from.frame())).unwrap()));
        prop_assert_eq!(usize::try_from(converted.wrote).unwrap(), converted.bytes.len());
        prop_assert!(converted.wrote <= room);
        prop_assert!(converted.wrote <= size(from, to, converted.used).unwrap_or(0));
    }

    /// 同じ形式の変換は、収まる全てのフレームをそのまま写す。
    #[test]
    fn the_same_format_copies(format in pcm(), source in vec(any::<u8>(), 0..400), room in 0..2000u32) {
        let converted = convert(format, format, &source, room).unwrap();
        let frame = usize::try_from(format.frame()).unwrap();
        let copied = source.len().min(usize::try_from(room).unwrap()).checked_div(frame).unwrap().saturating_mul(frame);
        prop_assert_eq!(&converted.bytes[..], &source[..copied]);
    }
}
