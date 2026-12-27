//! 標本を ADPCM に詰める。

use crate::pcm::Channels;
use sake_save::Save;
use super::*;

/// 圧縮がブロックを越えて持ち続ける、チャンネルごとの IMA ADPCM の歩幅の番号。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Strides {
    /// 左 (一つのチャンネルのときも)。
    #[save(1)]
    pub(super) left: u8,
    /// 右。
    #[save(2)]
    pub(super) right: u8,
}

/// `samples` を IMA ADPCM の一つのブロックにする。
///
/// # 契約
/// - 拒む: 頭の標本が足りなければ `None`
/// - 後: 頭は始めの標本と `strides` の番号、続きは [`ima`] が読む並びの差分。`strides` は最後の番号になる @test(sake::guests acmpack::the_default_host_matches_windows)
#[flux_rs::spec(fn(Channels, &[i16], &mut Strides) -> Option<Vec<u8>>)]
#[must_use]
pub fn pack_ima(channels: Channels, samples: &[i16], strides: &mut Strides) -> Option<Vec<u8>> {
    let mut block = Vec::with_capacity(samples.len());
    let (&first, rest) = samples.split_first()?;
    let mut left = Ima { level: first, index: strides.left };
    match channels {
        Channels::Mono => {
            block.extend(left.head());
            for &[one, two] in rest.as_chunks::<2>().0 {
                let low = left.pack(one);
                block.push(joined(left.pack(two), low));
            }
        }
        Channels::Stereo => {
            let (&second, rest) = rest.split_first()?;
            let mut right = Ima { level: second, index: strides.right };
            block.extend(left.head());
            block.extend(right.head());
            for frames in rest.as_chunks::<16>().0 {
                let mut lefts = [0; 4];
                let mut rights = [0; 4];
                for (&[one, two, three, four], (into_left, into_right)) in frames.as_chunks::<4>().0.iter().zip(lefts.iter_mut().zip(&mut rights)) {
                    let (left_low, right_low) = (left.pack(one), right.pack(two));
                    *into_left = joined(left.pack(three), left_low);
                    *into_right = joined(right.pack(four), right_low);
                }
                block.extend(lefts);
                block.extend(rights);
            }
            strides.right = right.index;
        }
    }
    strides.left = left.index;
    Some(block)
}

/// 一つのチャンネルを圧縮したもの。
#[derive(Debug)]
pub(super) struct Track {
    /// 係数の組の番号。
    pub(super) pair: u8,
    /// 始めの歩幅。
    pub(super) delta: i16,
    /// 始めの二つの標本 (二つ前、一つ前)。
    pub(super) start: [i16; 2],
    /// 続きの差分。
    pub(super) codes: Vec<u8>,
    /// 復号した標本との差の二乗の和。
    pub(super) error: u64,
}

impl Track {
    /// 標本 `samples` を、係数の組 `pair` と始めの歩幅 `delta` で圧縮する。
    ///
    /// # 契約
    /// - 拒む: 始めの二つの標本が足りないか、係数の番号が表の外なら `None`
    /// - 後: 三つ目からの標本ごとの差分 @test(sake::guests acmpack::the_default_host_matches_windows)
    pub(super) fn new(samples: &[i16], pair: u8, delta: i16) -> Option<Track> {
        let (&start, rest) = samples.split_first_chunk::<2>()?;
        let [before, last] = start;
        let mut state = Ms::new(Start { pair, delta, last, before })?;
        let (mut codes, mut error) = (Vec::with_capacity(rest.len()), 0u64);
        for level in rest {
            codes.push(state.pack(*level));
            let gap = u64::from(state.last.abs_diff(*level));
            error = error.saturating_add(gap.saturating_mul(gap));
        }
        Some(Track { pair, delta, start, codes, error })
    }

    /// 標本 `samples` を最も誤差の小さい係数の組で圧縮する。
    ///
    /// # 契約
    /// - 拒む: 始めの二つの標本が足りなければ `None`
    /// - 後: 歩幅は [`Ms::first_delta`] (五つに満たない標本は 0 を足して見る)。誤差が同じなら番号の小さい組 @test(sake::guests acmmode::the_default_host_matches_windows)
    pub(super) fn best(samples: &[i16]) -> Option<Track> {
        let (&start, rest) = samples.split_first_chunk::<2>()?;
        let mut next = [0; 3];
        for (slot, level) in next.iter_mut().zip(rest) {
            *slot = *level;
        }
        let tracks = (0u8..).zip(PAIRS).filter_map(|(pair, _)| Track::new(samples, pair, Ms::first_delta(pair, start, next)?));
        tracks.min_by_key(|track| track.error)
    }
}

/// `samples` を Microsoft ADPCM の一つのブロックにする。
///
/// # 契約
/// - 拒む: 頭の二つのフレームが足りなければ `None`
/// - 後: 頭はチャンネルごとの係数の番号、歩幅、始めの二つのフレームで、続きは [`ms`] が読む並びの差分。係数と歩幅は `care` の選び方 @test(sake::guests acmpack::the_default_host_matches_windows) @test(sake::guests acmmode::the_default_host_matches_windows)
#[must_use]
pub fn pack_ms(channels: Channels, samples: &[i16], care: Care) -> Option<Vec<u8>> {
    let pack = |samples: &[i16]| match care {
        Care::Quick => Track::new(samples, QUICK_PAIR, QUICK_DELTA),
        Care::Best => Track::best(samples),
    };
    let tracks = match channels {
        Channels::Mono => vec![pack(samples)?],
        Channels::Stereo => {
            let frames = samples.as_chunks::<2>().0;
            let (left, right): (Vec<i16>, Vec<i16>) = frames.iter().map(|&[left, right]| (left, right)).unzip();
            vec![pack(&left)?, pack(&right)?]
        }
    };
    let mut block = Vec::with_capacity(samples.len());
    block.extend(tracks.iter().map(|track| track.pair));
    block.extend(tracks.iter().flat_map(|track| track.delta.to_le_bytes()));
    block.extend(tracks.iter().flat_map(|Track { start: [_, last], .. }| last.to_le_bytes()));
    block.extend(tracks.iter().flat_map(|Track { start: [before, _], .. }| before.to_le_bytes()));
    let codes: Vec<u8> = match tracks.as_slice() {
        [left, right] => left.codes.iter().zip(&right.codes).flat_map(|(left, right)| [*left, *right]).collect(),
        tracks => tracks.iter().flat_map(|track| &track.codes).copied().collect(),
    };
    block.extend(codes.as_chunks::<2>().0.iter().map(|&[high, low]| joined(high, low)));
    Some(block)
}

/// 上と下の 4 ビットを合わせたバイト。
///
/// # 契約
/// - 後: 4 ビットの値の組なら、[`nibbles`] が同じ二つに戻すバイト @kani(acm_adpcm_narrow)
pub(super) const fn joined(high: u8, low: u8) -> u8 {
    (high << 4) | (low & 15)
}
