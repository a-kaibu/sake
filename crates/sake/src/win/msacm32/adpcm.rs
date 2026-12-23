//! ADPCM の復号と圧縮 (imaadp32.acm と msadp32.acm)。決まりは全て Windows 実機 (guest/acmadpcm.golden と guest/acmpack.golden) で測った。
//!
//! ブロックの頭がチャンネルごとの始めの状態を持ち、続く 4 ビットの差分を順に足す。二つのチャンネルの標本は交互に並べる。どの計算も
//! 32 ビットで回り込み、標本は 16 ビットに収める。頭が壊れた (表に無い番号の) ブロックは [`None`]。
//! 圧縮は、復号と同じ状態を進めながら、標本に近い差分を選ぶ。

use super::pcm::Channels;

#[cfg(kani)]
mod proofs;

/// IMA ADPCM の歩幅。
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337,
    371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484,
    7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Microsoft ADPCM の、差分ごとの歩幅の倍率 (256 が 1 倍)。
const ADAPTS: [i32; 16] = [230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230];

/// Microsoft ADPCM の標準の係数の組 (一つ前と二つ前の標本の倍率。256 が 1 倍)。
pub(super) const PAIRS: [(i16, i16); 7] = [(256, 0), (512, -256), (0, 0), (192, 64), (240, 0), (460, -208), (392, -232)];

/// Microsoft ADPCM の実時間の圧縮が使う係数の組の番号と、ブロックの始めの歩幅。
const QUICK_PAIR: u8 = 1;
const QUICK_DELTA: i16 = 128;

/// Microsoft ADPCM の圧縮の、ブロックの頭の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Care {
    /// 決まった係数と歩幅を使う (実時間)。
    Quick,
    /// 全ての係数で圧縮して、最も誤差の小さいものを選ぶ (ACM_STREAMOPENF_NONREALTIME)。
    Best,
}

/// `value` を 16 ビットに収める。
///
/// # 契約
/// - 後: 16 ビットに表せれば同じ値、他は近い方の端 @kani(acm_adpcm_narrow)
///
/// 篩型で絞らない: 値はどの値でも (端に収める)
#[flux_rs::spec(fn(i32) -> i16)]
fn narrow(value: i32) -> i16 {
    let [low, high, _, _] = value.clamp(-32768, 32767).to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// バイトの上と下の 4 ビット。
///
/// # 契約
/// - 後: (上の 4 ビット, 下の 4 ビット) @kani(acm_adpcm_narrow)
#[flux_rs::spec(fn(u8) -> (u8{v: v <= 15}, u8{v: v <= 15}))]
const fn nibbles(byte: u8) -> (u8, u8) {
    (byte / 16, byte % 16)
}

/// IMA ADPCM の一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ima {
    /// 今の標本。
    level: i16,
    /// 歩幅の番号。
    index: u8,
}

impl Ima {
    /// ブロックの頭の 4 バイト `[標本の下, 標本の上, 歩幅の番号, 使わない]` から。
    ///
    /// # 契約
    /// - 拒む: 番号が歩幅の表の外なら `None`
    /// - 後: 頭の標本と番号 @kani(acm_ima_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 頭はどの値でも (表の外は拒む)
    #[flux_rs::spec(fn([u8; _]) -> Option<Ima>)]
    pub(super) const fn new([low, high, index, _]: [u8; 4]) -> Option<Ima> {
        if index > 88 {
            return None;
        }
        Some(Ima { level: i16::from_le_bytes([low, high]), index })
    }

    /// 差分 `nibble` を足した次の標本。
    ///
    /// # 契約
    /// - 後: 歩幅の 1/8 と、下の 3 ビットの立つ 1・1/2・1/4 の和を、最上位が立てば引き、他は足して 16 ビットに収めた標本 @kani(acm_ima_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 差分は下の 4 ビットだけを見る
    #[flux_rs::spec(fn(&mut Self, u8) -> i16)]
    pub(super) fn next(&mut self, nibble: u8) -> i16 {
        let step = STEPS.get(usize::from(self.index)).copied().unwrap_or(0);
        let mut change = step / 8;
        if nibble & 4 != 0 {
            change = change.saturating_add(step);
        }
        if nibble & 2 != 0 {
            change = change.saturating_add(step / 2);
        }
        if nibble & 1 != 0 {
            change = change.saturating_add(step / 4);
        }
        let level = i32::from(self.level);
        self.level = narrow(if nibble & 8 != 0 { level.saturating_sub(change) } else { level.saturating_add(change) });
        let grown = match nibble & 7 {
            4 => self.index.saturating_add(2),
            5 => self.index.saturating_add(4),
            6 => self.index.saturating_add(6),
            7 => self.index.saturating_add(8),
            _ => self.index.saturating_sub(1),
        };
        self.index = if grown > 88 { 88 } else { grown };
        self.level
    }
}

impl Ima {
    /// 標本 `level` に最も近づける差分。状態もその差分で進める。
    ///
    /// # 契約
    /// - 後: 差の大きさから歩幅・その 1/2・その 1/4 を順に引けるだけ引いた 3 ビットと、負なら最上位 @kani(acm_ima_pack) @test(sake::guests acmpack::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 標本はどの値でも (差分は 4 ビット)
    #[flux_rs::spec(fn(&mut Self, i16) -> u8)]
    fn pack(&mut self, level: i16) -> u8 {
        let change = i32::from(level).saturating_sub(i32::from(self.level));
        let mut left = change.saturating_abs();
        let mut step = STEPS.get(usize::from(self.index)).copied().unwrap_or(0);
        let mut code = if change < 0 { 8 } else { 0 };
        for bit in [4, 2, 1] {
            if left >= step {
                code |= bit;
                left = left.saturating_sub(step);
            }
            step /= 2;
        }
        self.next(code);
        code
    }

    /// ブロックの頭の 4 バイト。
    ///
    /// # 契約
    /// - 後: [`Ima::new`] が同じ状態に戻すバイト @kani(acm_ima_pack)
    ///
    /// 篩型で絞らない: 状態はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 4])]
    const fn head(self) -> [u8; 4] {
        let [low, high] = self.level.to_le_bytes();
        [low, high, self.index, 0]
    }
}

/// Microsoft ADPCM の一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ms {
    /// 係数の組。
    pair: (i16, i16),
    /// 歩幅。
    delta: i32,
    /// 一つ前の標本。
    last: i16,
    /// 二つ前の標本。
    before: i16,
}

impl Ms {
    /// 圧縮するブロックの、係数の組 `pair` に合う始めの歩幅。
    ///
    /// # 契約
    /// - 拒む: 係数の番号が表の外なら `None`
    /// - 後: 三つ目から五つ目までの標本 `next` と、その前の二つから見込んだ値との差の大きさの和の 1/12。16 に満たなければ 16 @kani(acm_ms_first_delta) @test(sake::guests acmmode::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 標本はどの値でも (32 ビットに収まる和)
    #[flux_rs::spec(fn(u8, [i16; _], [i16; _]) -> Option<i16>)]
    fn first_delta(pair: u8, [before, last]: [i16; 2], next: [i16; 3]) -> Option<i16> {
        let mut state = Ms::new(pair, 0, last, before)?;
        let mut total = 0i32;
        for level in next {
            total = total.wrapping_add(state.expected().wrapping_sub(i32::from(level)).wrapping_abs());
            state = Ms { last: level, before: state.last, ..state };
        }
        let [low, high, ..] = (total / 12).max(16).to_le_bytes();
        Some(i16::from_le_bytes([low, high]))
    }

    /// 標本 `level` に最も近づける差分。状態もその差分で進める。
    ///
    /// # 契約
    /// - 後: 見込みとの差を歩幅で割り、0 の方へ切り捨てて符号つきの 4 ビットに収めた差分 @kani(acm_ms_pack) @test(sake::guests acmpack::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 標本はどの値でも (差分は 4 ビットに収める)
    #[flux_rs::spec(fn(&mut Self, i16) -> u8)]
    fn pack(&mut self, level: i16) -> u8 {
        let error = i32::from(level).wrapping_sub(self.expected());
        let code = error.checked_div(self.delta).unwrap_or(0).clamp(-8, 7);
        let [low, ..] = code.to_le_bytes();
        self.next(low % 16);
        low % 16
    }

    /// 前の二つの標本から見込む次の標本。
    ///
    /// # 契約
    /// - 後: 係数を掛けた和の 1/256 @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 標本はどの値でも (和は 32 ビットで回る)
    #[flux_rs::spec(fn(&Self) -> i32)]
    fn expected(&self) -> i32 {
        let (near, far) = self.pair;
        i32::from(self.last).wrapping_mul(i32::from(near)).wrapping_add(i32::from(self.before).wrapping_mul(i32::from(far))) >> 8
    }

    /// 頭の、係数の番号・歩幅・一つ前と二つ前の標本から。
    ///
    /// # 契約
    /// - 拒む: 係数の番号が表の外なら `None`
    /// - 後: 頭の値の状態 @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 頭はどの値でも (表の外は拒む)
    #[flux_rs::spec(fn(u8, i16, i16, i16) -> Option<Ms>)]
    pub(super) fn new(pair: u8, delta: i16, last: i16, before: i16) -> Option<Ms> {
        Some(Ms { pair: *PAIRS.get(usize::from(pair))?, delta: i32::from(delta), last, before })
    }

    /// 差分 `nibble` を足した次の標本。
    ///
    /// # 契約
    /// - 後: 前の二つの標本に係数を掛けた和の 1/256 に、符号つきの差分と歩幅の積を足して 16 ビットに収めた標本。歩幅は差分ごとの倍率を掛けた 16 以上の値になる @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 差分は下の 4 ビットだけを見る
    #[flux_rs::spec(fn(&mut Self, u8) -> i16)]
    pub(super) fn next(&mut self, nibble: u8) -> i16 {
        let code = nibble % 16;
        let signed = if code > 7 { i32::from(code).saturating_sub(16) } else { i32::from(code) };
        let level = narrow(self.expected().wrapping_add(signed.wrapping_mul(self.delta)));
        self.before = self.last;
        self.last = level;
        let adapt = ADAPTS.get(usize::from(code)).copied().unwrap_or(0);
        self.delta = (adapt.wrapping_mul(self.delta) >> 8).max(16);
        level
    }
}

/// 頭の `at` 番目のバイト。
///
/// # 契約
/// - 拒む: ブロックの外なら `None`
/// - 後: そのバイト @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u8>)]
fn byte(block: &[u8], at: usize) -> Option<u8> {
    block.get(at).copied()
}

/// 頭の `at` バイト目からの 16 ビットの値。
///
/// # 契約
/// - 拒む: ブロックの外なら `None`
/// - 後: 小さい端の順の値 @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<i16>)]
fn word(block: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes([byte(block, at)?, byte(block, at.checked_add(1)?)?]))
}

/// IMA ADPCM のブロックの標本。
///
/// # 契約
/// - 拒む: 頭が足りないか、どちらかのチャンネルの頭が壊れていれば `None`
/// - 後: 頭の標本と、差分の下の 4 ビットから順の標本。二つのチャンネルは 4 バイトずつ交互の差分を、一つずつ交互に並べる @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: ブロックはどの長さでも (足りなければ拒む)
#[flux_rs::spec(fn(Channels, &[u8]) -> Option<Vec<i16>>)]
pub(super) fn ima(channels: Channels, block: &[u8]) -> Option<Vec<i16>> {
    let mut samples = Vec::with_capacity(block.len().saturating_mul(2));
    let (head, rest) = block.split_first_chunk::<4>()?;
    let mut left = Ima::new(*head)?;
    samples.push(left.level);
    match channels {
        Channels::Mono => {
            for &codes in rest {
                let (high, low) = nibbles(codes);
                samples.push(left.next(low));
                samples.push(left.next(high));
            }
        }
        Channels::Stereo => {
            let (head, rest) = rest.split_first_chunk::<4>()?;
            let mut right = Ima::new(*head)?;
            samples.push(right.level);
            for pair in rest.as_chunks::<8>().0 {
                let (lefts, rights) = pair.split_at(4);
                for (&one, &two) in lefts.iter().zip(rights) {
                    let ((left_high, left_low), (right_high, right_low)) = (nibbles(one), nibbles(two));
                    samples.push(left.next(left_low));
                    samples.push(right.next(right_low));
                    samples.push(left.next(left_high));
                    samples.push(right.next(right_high));
                }
            }
        }
    }
    Some(samples)
}

/// Microsoft ADPCM のブロックの標本。
///
/// # 契約
/// - 拒む: 頭が足りないか、どちらかのチャンネルの頭が壊れていれば `None`
/// - 後: 頭の二つ前と一つ前の標本と、差分の上の 4 ビットから順の標本。二つのチャンネルは上が左、下が右 @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: ブロックはどの長さでも (足りなければ拒む)
#[flux_rs::spec(fn(Channels, &[u8]) -> Option<Vec<i16>>)]
pub(super) fn ms(channels: Channels, block: &[u8]) -> Option<Vec<i16>> {
    let mut samples = Vec::with_capacity(block.len().saturating_mul(2));
    match channels {
        Channels::Mono => {
            let mut one = Ms::new(byte(block, 0)?, word(block, 1)?, word(block, 3)?, word(block, 5)?)?;
            samples.extend([one.before, one.last]);
            for &codes in block.get(7..)? {
                let (high, low) = nibbles(codes);
                samples.push(one.next(high));
                samples.push(one.next(low));
            }
        }
        Channels::Stereo => {
            let mut left = Ms::new(byte(block, 0)?, word(block, 2)?, word(block, 6)?, word(block, 10)?)?;
            let mut right = Ms::new(byte(block, 1)?, word(block, 4)?, word(block, 8)?, word(block, 12)?)?;
            samples.extend([left.before, right.before, left.last, right.last]);
            for &codes in block.get(14..)? {
                let (high, low) = nibbles(codes);
                samples.push(left.next(high));
                samples.push(right.next(low));
            }
        }
    }
    Some(samples)
}

/// 圧縮がブロックを越えて持ち続ける、チャンネルごとの IMA ADPCM の歩幅の番号。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Strides {
    /// 左 (一つのチャンネルのときも)。
    left: u8,
    /// 右。
    right: u8,
}

/// `samples` を IMA ADPCM の一つのブロックにする。
///
/// # 契約
/// - 拒む: 頭の標本が足りなければ `None`
/// - 後: 頭は始めの標本と `strides` の番号、続きは [`ima`] が読む並びの差分。`strides` は最後の番号になる @test(sake::guests acmpack::the_default_host_matches_windows)
/// - 変える: strides
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 標本の数はどの値でも (足りなければ拒む)
#[flux_rs::spec(fn(Channels, &[i16], &mut Strides) -> Option<Vec<u8>>)]
pub(super) fn pack_ima(channels: Channels, samples: &[i16], strides: &mut Strides) -> Option<Vec<u8>> {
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
struct Track {
    /// 係数の組の番号。
    pair: u8,
    /// 始めの歩幅。
    delta: i16,
    /// 始めの二つの標本 (二つ前、一つ前)。
    start: [i16; 2],
    /// 続きの差分。
    codes: Vec<u8>,
    /// 復号した標本との差の二乗の和。
    error: u64,
}

impl Track {
    /// 標本 `samples` を、係数の組 `pair` と始めの歩幅 `delta` で圧縮する。
    ///
    /// # 契約
    /// - 拒む: 始めの二つの標本が足りないか、係数の番号が表の外なら `None`
    /// - 後: 三つ目からの標本ごとの差分 @test(sake::guests acmpack::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 標本の数はどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(&[i16], u8, i16) -> Option<Track>)]
    fn new(samples: &[i16], pair: u8, delta: i16) -> Option<Track> {
        let (&start, rest) = samples.split_first_chunk::<2>()?;
        let [before, last] = start;
        let mut state = Ms::new(pair, delta, last, before)?;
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
    ///
    /// 篩型で絞らない: 標本の数はどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(&[i16]) -> Option<Track>)]
    fn best(samples: &[i16]) -> Option<Track> {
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
///
/// 篩型で絞らない: 標本の数はどの値でも (足りなければ拒む)
#[flux_rs::spec(fn(Channels, &[i16], Care) -> Option<Vec<u8>>)]
pub(super) fn pack_ms(channels: Channels, samples: &[i16], care: Care) -> Option<Vec<u8>> {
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
///
/// 篩型で絞らない: どの値でも (下の 4 ビットずつを使う)
#[flux_rs::spec(fn(u8, u8) -> u8)]
const fn joined(high: u8, low: u8) -> u8 {
    (high << 4) | (low & 15)
}
