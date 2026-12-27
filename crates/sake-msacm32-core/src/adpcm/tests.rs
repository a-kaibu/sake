//! ADPCM の復号と圧縮の性質。個々の値は guest/acmadpcm.golden と guest/acmpack.golden と比べる (sake の試験)。ここでは、どんな入力でも
//! 保つ形 (標本の数、拒む条件、圧縮と復号の状態が揃うこと) を確かめる。

use proptest::collection::vec;
use proptest::prelude::*;

use super::pack::{Track, joined};
use super::{Care, Ima, Ms, PAIRS, Strides, ima, ms, nibbles, pack_ima, pack_ms};
use crate::pcm::Channels;

fn channels() -> impl Strategy<Value = Channels> {
    prop_oneof![Just(Channels::Mono), Just(Channels::Stereo)]
}

/// 頭の歩幅の番号。表の端の前後も混ぜる。
fn index() -> impl Strategy<Value = u8> {
    prop_oneof![0..89u8, 87..91u8, any::<u8>()]
}

/// 符号化した状態が追う高さ。一つのチャンネルの IMA の圧縮を、ブロックの並びを作らずに追う。
fn tracked(first: i16, index: u8, rest: &[i16]) -> Vec<i16> {
    let mut state = Ima { level: first, index };
    let mut levels = vec![first];
    for &level in rest {
        state.pack(level);
        levels.push(state.level);
    }
    levels
}

/// 差の二乗の和。
fn gaps(decoded: &[i16], samples: &[i16]) -> u64 {
    decoded.iter().zip(samples).map(|(decoded, sample)| u64::from(decoded.abs_diff(*sample))).map(|gap| gap.saturating_mul(gap)).fold(0, u64::saturating_add)
}

/// 一つのチャンネルの標本。
fn side(samples: &[i16], at: usize) -> Vec<i16> {
    samples.iter().skip(at).step_by(2).copied().collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]
    #[test]
    fn a_byte_is_its_two_nibbles(byte: u8) {
        let (high, low) = nibbles(byte);
        prop_assert_eq!(joined(high, low), byte);
    }

    /// IMA の復号は、頭の番号が表の内ならブロックの長さで決まる数の標本を返し、外なら拒む。
    #[test]
    fn ima_blocks_decode_to_their_length(channels in channels(), mut block in vec(any::<u8>(), 0..300), indexes in [index(), index()]) {
        for (byte, index) in block.iter_mut().skip(2).step_by(4).zip(indexes) {
            *byte = index;
        }
        let heads = match channels {
            Channels::Mono => 4,
            Channels::Stereo => 8,
        };
        let sound = block.len() >= heads && block.iter().skip(2).step_by(4).take(heads / 4).all(|&index| index <= 88);
        let expected = sound.then(|| match channels {
            Channels::Mono => block.len().saturating_sub(heads).saturating_mul(2).saturating_add(1),
            Channels::Stereo => (block.len().saturating_sub(heads) / 8).saturating_mul(16).saturating_add(2),
        });
        prop_assert_eq!(ima(channels, &block).map(|samples| samples.len()), expected);
    }

    /// Microsoft の復号は、頭の係数の番号が表の内ならブロックの長さで決まる数の標本を返し、外なら拒む。
    #[test]
    fn ms_blocks_decode_to_their_length(channels in channels(), mut block in vec(any::<u8>(), 0..300), pairs in [0..9u8, 0..9u8]) {
        let (heads, count) = match channels {
            Channels::Mono => (7, 1),
            Channels::Stereo => (14, 2),
        };
        for (byte, pair) in block.iter_mut().zip(pairs).take(count) {
            *byte = pair;
        }
        let sound = block.len() >= heads && pairs.iter().take(count).all(|&pair| usize::from(pair) < PAIRS.len());
        let expected = sound.then(|| block.len().saturating_sub(heads).saturating_add(count).saturating_mul(2));
        prop_assert_eq!(ms(channels, &block).map(|samples| samples.len()), expected);
    }

    /// 圧縮した IMA のブロックを復号すると、圧縮が追った高さになる。次のブロックの番号は表の内。
    #[test]
    fn packed_ima_decodes_to_what_the_packer_tracked(channels in channels(), samples in vec(any::<i16>(), 0..200), left in 0..89u8, right in 0..89u8) {
        let mut strides = Strides { left, right };
        let before = strides;
        let Some(block) = pack_ima(channels, &samples, &mut strides) else {
            prop_assert!(samples.len() < usize::try_from(channels.count()).unwrap());
            prop_assert_eq!(strides, before);
            return Ok(());
        };
        prop_assert!(strides.left <= 88 && strides.right <= 88);
        let decoded = ima(channels, &block).unwrap();
        match channels {
            Channels::Mono => {
                let used = samples.len().saturating_sub(1) & !1;
                prop_assert_eq!(decoded, tracked(samples[0], left, &samples[1..=used]));
            }
            Channels::Stereo => {
                let used = (samples.len().saturating_sub(2) / 16).saturating_mul(16).saturating_add(2);
                let (lefts, rights) = (side(&samples[..used], 0), side(&samples[..used], 1));
                prop_assert_eq!(side(&decoded, 0), tracked(lefts[0], left, &lefts[1..]));
                prop_assert_eq!(side(&decoded, 1), tracked(rights[0], right, &rights[1..]));
            }
        }
    }

    /// 圧縮した Microsoft のブロックを復号した誤差は、圧縮が数えた誤差と同じ (圧縮と復号の状態が揃う)。
    #[test]
    fn packed_ms_decodes_with_the_counted_error(samples in vec(any::<i16>(), 2..200), pair in 0..7u8, delta in 16..i16::MAX) {
        let track = Track::new(&samples, pair, delta).unwrap();
        let mut block = vec![pair];
        block.extend(delta.to_le_bytes());
        block.extend(samples[1].to_le_bytes());
        block.extend(samples[0].to_le_bytes());
        block.extend(track.codes.as_chunks::<2>().0.iter().map(|&[high, low]| joined(high, low)));
        let decoded = ms(Channels::Mono, &block).unwrap();
        let used = decoded.len();
        let mut even = track.codes.clone();
        even.truncate(used.saturating_sub(2));
        prop_assert_eq!(&decoded[..2], &samples[..2]);
        let counted = Track::new(&samples[..used], pair, delta).unwrap();
        prop_assert_eq!(counted.codes, even);
        prop_assert_eq!(gaps(&decoded, &samples), counted.error);
    }

    /// 丁寧な圧縮は、どの係数の組よりも誤差が大きくない。
    #[test]
    fn the_best_pair_has_the_least_error(samples in vec(any::<i16>(), 5..120)) {
        let best = Track::best(&samples).unwrap();
        let next = [samples[2], samples[3], samples[4]];
        for pair in 0..7u8 {
            let delta = Ms::first_delta(pair, [samples[0], samples[1]], next).unwrap();
            prop_assert!(best.error <= Track::new(&samples, pair, delta).unwrap().error);
        }
    }

    /// 二つのチャンネルの Microsoft の圧縮は、それぞれを一つのチャンネルとして圧縮した差分になる。
    #[test]
    fn stereo_ms_packs_each_side(samples in vec(any::<i16>(), 4..200), care in prop_oneof![Just(Care::Quick), Just(Care::Best)]) {
        let block = pack_ms(Channels::Stereo, &samples, care).unwrap();
        let used = samples.len() & !1;
        let decoded = ms(Channels::Stereo, &block).unwrap();
        // 頭は始めの二つのフレーム。
        prop_assert_eq!(&decoded[..4], &samples[..4]);
        for at in 0..2 {
            let alone = ms(Channels::Mono, &pack_ms(Channels::Mono, &side(&samples[..used], at), care).unwrap()).unwrap();
            let both = side(&decoded, at);
            prop_assert_eq!(&both[..alone.len()], &alone[..]);
        }
    }
}
